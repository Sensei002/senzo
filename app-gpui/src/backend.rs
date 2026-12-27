use anyhow::Context as _;
use std::sync::OnceLock;
use tokio::runtime::{Builder, Runtime};

#[derive(Clone, Debug)]
pub struct LocalProfileSummary {
    pub name: String,
    pub profile_count: usize,
    pub database_path: String,
}

static SERVICE_RUNTIME: OnceLock<Runtime> = OnceLock::new();
static LOCAL_PROFILE: OnceLock<LocalProfileSummary> = OnceLock::new();

/// Initializes the shared local storage services once for this process.
pub fn start() -> anyhow::Result<()> {
    let runtime = Builder::new_multi_thread()
        .enable_all()
        .thread_name("senzo-gpui-services")
        .build()
        .context("failed to create SENZO service runtime")?;
    SERVICE_RUNTIME
        .set(runtime)
        .map_err(|_| anyhow::anyhow!("SENZO service runtime was already initialized"))?;

    let runtime = SERVICE_RUNTIME
        .get()
        .expect("service runtime was just installed");
    let summary = runtime.block_on(initialize_local_storage())?;
    LOCAL_PROFILE
        .set(summary)
        .map_err(|_| anyhow::anyhow!("SENZO local profile was already initialized"))?;
    Ok(())
}

pub fn summary() -> Option<&'static LocalProfileSummary> {
    LOCAL_PROFILE.get()
}

async fn initialize_local_storage() -> anyhow::Result<LocalProfileSummary> {
    core_env::install_runtime_handle(tokio::runtime::Handle::current());

    let paths = senzo_storage::paths::initialize()
        .context("could not initialize the SENZO application data directory")?;
    senzo_storage::db::init_db(paths.database())
        .await
        .context("could not open the existing SENZO local database")?;

    let connection = senzo_storage::db::get_conn()
        .await
        .context("could not acquire the SENZO database connection")?;

    let mut active_rows = connection
        .query(
            "SELECT p.name
             FROM local_profiles p
             INNER JOIN app_state s ON s.value = p.id
             WHERE s.key = 'active_profile_id'
             LIMIT 1",
            (),
        )
        .await
        .context("could not read the active local profile")?;
    let active_profile = active_rows
        .next()
        .await?
        .map(|row| row.get::<String>(0))
        .transpose()?
        .unwrap_or_else(|| "Local Profile".to_owned());
    drop(active_rows);

    let mut count_rows = connection
        .query("SELECT COUNT(*) FROM local_profiles", ())
        .await
        .context("could not count local profiles")?;
    let profile_count = count_rows
        .next()
        .await?
        .map(|row| row.get::<i64>(0))
        .transpose()?
        .unwrap_or_default()
        .max(0) as usize;

    Ok(LocalProfileSummary {
        name: active_profile,
        profile_count,
        database_path: paths.database().to_string_lossy().into_owned(),
    })
}
