use std::{
    ffi::OsString,
    io::{BufRead, BufReader, ErrorKind, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

const INSTANCE_ADDRESS: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 35_985);
const PROTOCOL_MAGIC: &str = "SENZO-GPUI/1";
const MAX_COMMAND_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AppCommand {
    Activate,
    Open(String),
    Quit,
    PlayerToggle,
    PlayerPlay,
    PlayerPause,
    PlayerStop,
    PlayerNext,
    PlayerSeekRelativeSecs(i64),
    PlayerSeekFraction(u32),
}

pub struct PrimaryInstance {
    pub initial_command: Option<AppCommand>,
    pub commands: Receiver<AppCommand>,
    pub start_hidden: bool,
}

pub enum InstanceStartup {
    Primary(PrimaryInstance),
    Forwarded,
}

#[derive(Default)]
struct StartupArguments {
    command: Option<String>,
    start_hidden: bool,
}

pub fn acquire(args: impl IntoIterator<Item = OsString>) -> anyhow::Result<InstanceStartup> {
    let arguments = parse_arguments(args);
    let initial_command = arguments.command.map(AppCommand::Open);

    let listener = match TcpListener::bind(INSTANCE_ADDRESS) {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::AddrInUse => {
            let command = initial_command.unwrap_or(AppCommand::Activate);
            forward(command)?;
            return Ok(InstanceStartup::Forwarded);
        }
        Err(error) => {
            return Err(anyhow::anyhow!(
                "failed to reserve the SENZO GPUI instance endpoint {INSTANCE_ADDRESS}: {error}"
            ));
        }
    };

    let (commands_tx, commands_rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("senzo-gpui-single-instance".to_owned())
        .spawn(move || accept_commands(listener, commands_tx))
        .map_err(|error| anyhow::anyhow!("failed to start single-instance listener: {error}"))?;

    Ok(InstanceStartup::Primary(PrimaryInstance {
        initial_command,
        commands: commands_rx,
        start_hidden: arguments.start_hidden,
    }))
}

fn parse_arguments(args: impl IntoIterator<Item = OsString>) -> StartupArguments {
    let mut parsed = StartupArguments::default();
    for argument in args.into_iter().skip(1) {
        let Some(argument) = argument.to_str() else {
            continue;
        };
        if argument == "--start-hidden" {
            parsed.start_hidden = true;
        } else if parsed.command.is_none() && is_open_command(argument) {
            parsed.command = Some(argument.to_owned());
        }
    }
    parsed
}

fn is_open_command(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("stremio:")
        || lower.starts_with("magnet:")
        || lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.ends_with(".torrent")
}

fn accept_commands(listener: TcpListener, commands: Sender<AppCommand>) {
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                tracing::warn!(%error, "single-instance command listener stopped");
                return;
            }
        };
        let peer = match stream.peer_addr() {
            Ok(peer) => peer,
            Err(_) => continue,
        };
        if !peer.ip().is_loopback() {
            continue;
        }
        let commands = commands.clone();
        std::thread::Builder::new()
            .name("senzo-gpui-single-instance-cmd".to_owned())
            .spawn(move || {
                if let Err(error) = receive_command(stream, commands) {
                    tracing::warn!(%error, %peer, "rejected single-instance command");
                }
            })
            .ok();
    }
}

fn receive_command(mut stream: TcpStream, commands: Sender<AppCommand>) -> anyhow::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(3))).ok();
    let command = {
        let mut reader = BufReader::new(&mut stream);
        let magic = read_bounded_line(&mut reader)?;
        if magic != PROTOCOL_MAGIC {
            return Err(anyhow::anyhow!("unexpected instance protocol"));
        }
        decode_command(&read_bounded_line(&mut reader)?)?
    };

    commands
        .send(command)
        .map_err(|_| anyhow::anyhow!("primary instance is shutting down"))?;
    stream.write_all(b"OK\n")?;
    stream.flush()?;
    Ok(())
}

fn forward(command: AppCommand) -> anyhow::Result<()> {
    let mut stream = TcpStream::connect_timeout(&std::net::SocketAddr::V4(INSTANCE_ADDRESS), Duration::from_secs(3))
        .map_err(|error| {
            anyhow::anyhow!(
                "another process owns the SENZO GPUI instance endpoint, but it could not be reached: {error}"
            )
        })?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(3))).ok();
    let encoded = encode_command(&command)?;
    stream.write_all(format!("{PROTOCOL_MAGIC}\n{encoded}\n").as_bytes())?;
    stream.flush()?;

    let mut response = String::new();
    BufReader::new(&mut stream).read_line(&mut response)?;
    if !response.trim().eq_ignore_ascii_case("OK") {
        return Err(anyhow::anyhow!(
            "existing SENZO GPUI instance rejected forwarded command"
        ));
    }
    Ok(())
}

fn encode_command(command: &AppCommand) -> anyhow::Result<String> {
    match command {
        AppCommand::Activate => Ok("ACTIVATE".to_owned()),
        AppCommand::Open(value) => {
            if value.len() > MAX_COMMAND_BYTES {
                return Err(anyhow::anyhow!("command is too large"));
            }
            Ok(format!("OPEN\t{value}"))
        }
        AppCommand::Quit => Ok("QUIT".to_owned()),
        AppCommand::PlayerToggle => Ok("PLAYER_TOGGLE".to_owned()),
        AppCommand::PlayerPlay => Ok("PLAYER_PLAY".to_owned()),
        AppCommand::PlayerPause => Ok("PLAYER_PAUSE".to_owned()),
        AppCommand::PlayerStop => Ok("PLAYER_STOP".to_owned()),
        AppCommand::PlayerNext => Ok("PLAYER_NEXT".to_owned()),
        AppCommand::PlayerSeekRelativeSecs(delta) => Ok(format!("PLAYER_SEEK_REL\t{delta}")),
        AppCommand::PlayerSeekFraction(fraction_bits) => Ok(format!(
            "PLAYER_SEEK_FRAC\t{}",
            f32::from_bits(*fraction_bits)
        )),
    }
}

fn decode_command(line: &str) -> anyhow::Result<AppCommand> {
    if line == "ACTIVATE" {
        return Ok(AppCommand::Activate);
    }
    if line == "QUIT" {
        return Ok(AppCommand::Quit);
    }
    if line == "PLAYER_TOGGLE" {
        return Ok(AppCommand::PlayerToggle);
    }
    if line == "PLAYER_PLAY" {
        return Ok(AppCommand::PlayerPlay);
    }
    if line == "PLAYER_PAUSE" {
        return Ok(AppCommand::PlayerPause);
    }
    if line == "PLAYER_STOP" {
        return Ok(AppCommand::PlayerStop);
    }
    if line == "PLAYER_NEXT" {
        return Ok(AppCommand::PlayerNext);
    }
    if let Some(value) = line.strip_prefix("PLAYER_SEEK_REL\t") {
        let delta = value
            .trim()
            .parse::<i64>()
            .map_err(|_| anyhow::anyhow!("invalid seek delta"))?;
        return Ok(AppCommand::PlayerSeekRelativeSecs(delta));
    }
    if let Some(value) = line.strip_prefix("PLAYER_SEEK_FRAC\t") {
        let fraction = value
            .trim()
            .parse::<f32>()
            .map_err(|_| anyhow::anyhow!("invalid seek fraction"))?;
        if !fraction.is_finite() {
            return Err(anyhow::anyhow!("invalid seek fraction"));
        }
        return Ok(AppCommand::PlayerSeekFraction(
            fraction.clamp(0.0, 1.0).to_bits(),
        ));
    }
    if let Some(value) = line.strip_prefix("OPEN\t") {
        if is_open_command(value) {
            return Ok(AppCommand::Open(value.to_owned()));
        }
        return Err(anyhow::anyhow!("unsupported open command"));
    }
    Err(anyhow::anyhow!("unknown command"))
}

fn read_bounded_line(reader: &mut BufReader<&mut TcpStream>) -> anyhow::Result<String> {
    let mut line = String::new();
    let bytes = reader.read_line(&mut line)?;
    if bytes == 0 || line.len() > MAX_COMMAND_BYTES {
        return Err(anyhow::anyhow!("empty or oversized command"));
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_arguments_extracts_start_hidden_and_link() {
        let args = [
            OsString::from("senzo-gpui"),
            OsString::from("--start-hidden"),
            OsString::from("stremio:///detail/movie/tt1254207"),
        ];
        let parsed = parse_arguments(args);
        assert!(parsed.start_hidden);
        assert_eq!(
            parsed.command.as_deref(),
            Some("stremio:///detail/movie/tt1254207")
        );
    }
}
