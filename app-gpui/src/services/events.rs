//! Typed service events and per-subscriber subscriptions.
#![allow(dead_code)]
//!
//! GPUI views render from immutable snapshots, but shell actions such as
//! toasts and future pages also need field-level change notifications. The hub
//! keeps one bounded-by-topic queue per subscriber and filters events by
//! [`SnapshotTopic`]. Snapshots are state, so only the latest queued snapshot
//! per topic is kept while notices are never coalesced. Dropping the
//! [`Subscription`] unsubscribes immediately; `close()` ends every receiver
//! cleanly.

use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    sync::{Arc, Mutex, PoisonError},
};

use tokio::sync::Notify;

use crate::services::snapshot::AppSnapshot;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SnapshotTopic {
    Board,
    Discover,
    Search,
    Library,
    Calendar,
    Details,
    Addons,
    Plugins,
    DirectSources,
    Downloads,
    LocalLibrary,
    Settings,
    Player,
    Services,
}

impl SnapshotTopic {
    pub const COUNT: usize = 14;
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TopicFilter {
    /// `None` subscribes to every topic.
    topics: Option<BTreeSet<SnapshotTopic>>,
}

impl TopicFilter {
    pub fn all() -> Self {
        Self { topics: None }
    }

    pub fn only(topics: impl IntoIterator<Item = SnapshotTopic>) -> Self {
        Self {
            topics: Some(topics.into_iter().collect()),
        }
    }

    pub fn matches(&self, topic: SnapshotTopic) -> bool {
        self.topics
            .as_ref()
            .is_none_or(|topics| topics.contains(&topic))
    }
}

#[derive(Clone, Debug)]
pub enum ServiceEventPayload {
    Snapshot { snapshot: Arc<AppSnapshot> },
    Notice { message: String },
}

#[derive(Clone, Debug)]
pub struct ServiceEvent {
    pub sequence: u64,
    pub topic: SnapshotTopic,
    pub payload: ServiceEventPayload,
}

impl ServiceEvent {
    pub fn snapshot(&self) -> Option<&Arc<AppSnapshot>> {
        match &self.payload {
            ServiceEventPayload::Snapshot { snapshot } => Some(snapshot),
            ServiceEventPayload::Notice { .. } => None,
        }
    }

    pub fn notice(&self) -> Option<&str> {
        match &self.payload {
            ServiceEventPayload::Notice { message } => Some(message),
            ServiceEventPayload::Snapshot { .. } => None,
        }
    }
}

pub struct Subscription {
    id: u64,
    hub: Arc<EventHub>,
    queue: Arc<Mutex<VecDeque<Arc<ServiceEvent>>>>,
    wake: Arc<Notify>,
}

impl Subscription {
    /// Returns the oldest unseen matching event, if one is buffered.
    pub fn try_recv(&mut self) -> Option<Arc<ServiceEvent>> {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }

    /// Waits for the next unseen matching event. Returns `None` once the hub
    /// is closed and the subscription queue has been drained.
    pub async fn recv(&mut self) -> Option<Arc<ServiceEvent>> {
        loop {
            if let Some(event) = self.try_recv() {
                return Some(event);
            }
            if self.hub.is_closed() {
                return self.try_recv();
            }
            // Every publish notifies once, and `notify_one` stores a permit if
            // nobody is waiting yet, so a publish between `try_recv` and
            // `notified().await` cannot be lost.
            self.wake.notified().await;
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.hub.unsubscribe(self.id);
    }
}

impl std::fmt::Debug for Subscription {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Subscription")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

struct Subscriber {
    filter: TopicFilter,
    queue: Arc<Mutex<VecDeque<Arc<ServiceEvent>>>>,
    wake: Arc<Notify>,
}

#[derive(Default)]
struct HubInner {
    next_subscriber_id: u64,
    sequence: u64,
    subscribers: HashMap<u64, Subscriber>,
    closed: bool,
}

pub struct EventHub {
    inner: Mutex<HubInner>,
}

impl Default for EventHub {
    fn default() -> Self {
        Self {
            inner: Mutex::new(HubInner::default()),
        }
    }
}

impl EventHub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn subscribe(self: &Arc<Self>, filter: TopicFilter) -> Subscription {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let wake = Arc::new(Notify::new());
        let id = inner.next_subscriber_id;
        inner.next_subscriber_id += 1;
        if !inner.closed {
            inner.subscribers.insert(
                id,
                Subscriber {
                    filter,
                    queue: Arc::clone(&queue),
                    wake: Arc::clone(&wake),
                },
            );
        }
        drop(inner);
        Subscription {
            id,
            hub: Arc::clone(self),
            queue,
            wake,
        }
    }

    fn unsubscribe(&self, id: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.subscribers.remove(&id);
    }

    fn publish_to(&self, topic: SnapshotTopic, payload: ServiceEventPayload) -> usize {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if inner.closed {
            return 0;
        }
        let mut notified = 0;
        let mut sequence = inner.sequence;
        for subscriber in inner.subscribers.values() {
            if !subscriber.filter.matches(topic) {
                continue;
            }
            sequence += 1;
            let event = Arc::new(ServiceEvent {
                sequence,
                topic,
                payload: payload.clone(),
            });
            let mut queue = subscriber
                .queue
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // Snapshots carry full state, so replace older queued snapshots
            // for the same topic instead of letting them pile up behind a
            // slow consumer. Notices always keep their order.
            if matches!(payload, ServiceEventPayload::Snapshot { .. }) {
                queue.retain(|queued| {
                    !(queued.topic == topic
                        && matches!(queued.payload, ServiceEventPayload::Snapshot { .. }))
                });
            }
            queue.push_back(event);
            drop(queue);
            subscriber.wake.notify_one();
            notified += 1;
        }
        inner.sequence = sequence;
        notified
    }

    /// Publishes one snapshot event per changed topic. Returns the number of
    /// subscriber deliveries that were queued.
    pub fn publish_snapshot(
        &self,
        snapshot: Arc<AppSnapshot>,
        changed_topics: &[SnapshotTopic],
    ) -> usize {
        let mut total = 0;
        for topic in changed_topics {
            total += self.publish_to(
                *topic,
                ServiceEventPayload::Snapshot {
                    snapshot: Arc::clone(&snapshot),
                },
            );
        }
        total
    }

    pub fn publish_notice(&self, topic: SnapshotTopic, message: impl Into<String>) -> usize {
        self.publish_to(
            topic,
            ServiceEventPayload::Notice {
                message: message.into(),
            },
        )
    }

    /// Ends every subscription. Receivers drain any unseen events first and
    /// then observe `None`.
    pub fn close(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.closed = true;
        for subscriber in inner.subscribers.values() {
            subscriber.wake.notify_one();
        }
        inner.subscribers.clear();
    }

    pub fn is_closed(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .closed
    }

    pub fn subscriber_count(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .subscribers
            .len()
    }
}

/// Computes which snapshot topics changed between two projections. Topics are
/// only emitted when their projected values differ, keeping busy unrelated
/// state (for example background metadata refreshes) from waking every page.
pub fn changed_topics(previous: &AppSnapshot, next: &AppSnapshot) -> Vec<SnapshotTopic> {
    let mut topics = Vec::new();
    if previous.catalogs != next.catalogs
        || previous.continue_watching != next.continue_watching
        || previous.hero_slides != next.hero_slides
        || previous.board_loading != next.board_loading
        || previous.board_error_count != next.board_error_count
        || previous.show_server_warning != next.show_server_warning
        || previous.streaming_server_available != next.streaming_server_available
        || previous.streaming_server_error != next.streaming_server_error
    {
        topics.push(SnapshotTopic::Board);
    }
    if previous.discover != next.discover {
        topics.push(SnapshotTopic::Discover);
    }
    if previous.search != next.search {
        topics.push(SnapshotTopic::Search);
    }
    if previous.library != next.library || previous.library_count != next.library_count {
        topics.push(SnapshotTopic::Library);
    }
    if previous.calendar != next.calendar {
        topics.push(SnapshotTopic::Calendar);
    }
    if previous.details != next.details {
        topics.push(SnapshotTopic::Details);
    }
    if previous.addons != next.addons {
        topics.push(SnapshotTopic::Addons);
    }
    if previous.plugins != next.plugins {
        topics.push(SnapshotTopic::Plugins);
    }
    if previous.direct_sources != next.direct_sources {
        topics.push(SnapshotTopic::DirectSources);
    }
    if previous.downloads != next.downloads {
        topics.push(SnapshotTopic::Downloads);
    }
    if previous.local_library != next.local_library {
        topics.push(SnapshotTopic::LocalLibrary);
    }
    if previous.settings != next.settings {
        topics.push(SnapshotTopic::Settings);
    }
    if previous.player != next.player {
        topics.push(SnapshotTopic::Player);
    }
    if previous.profile_name != next.profile_name
        || previous.profile_count != next.profile_count
        || previous.addon_count != next.addon_count
    {
        topics.push(SnapshotTopic::Services);
    }
    topics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(profile: &str) -> AppSnapshot {
        AppSnapshot {
            profile_name: profile.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn topic_filter_matches_all_and_selected_topics() {
        let all = TopicFilter::all();
        assert!(all.matches(SnapshotTopic::Board));
        assert!(all.matches(SnapshotTopic::Search));
        let only = TopicFilter::only([SnapshotTopic::Discover]);
        assert!(only.matches(SnapshotTopic::Discover));
        assert!(!only.matches(SnapshotTopic::Board));
    }

    #[test]
    fn changed_topics_emits_only_changed_fields() {
        let first = snapshot("Local");
        let mut second = snapshot("Local");
        second.discover.active_type = "Series".to_owned();
        assert_eq!(
            changed_topics(&first, &second),
            vec![SnapshotTopic::Discover]
        );

        let mut third = first.clone();
        third.profile_name = "Other".to_owned();
        assert_eq!(
            changed_topics(&first, &third),
            vec![SnapshotTopic::Services]
        );
    }

    #[test]
    fn subscription_receives_filtered_snapshot_events() {
        let hub = EventHub::new();
        let mut board = hub.subscribe(TopicFilter::only([SnapshotTopic::Board]));
        let mut discover = hub.subscribe(TopicFilter::all());

        let first = Arc::new(snapshot("Local"));
        assert_eq!(
            hub.publish_snapshot(first.clone(), &[SnapshotTopic::Board]),
            2
        );
        let board_event = board.try_recv().expect("board event");
        assert_eq!(board_event.topic, SnapshotTopic::Board);
        assert_eq!(
            board_event.snapshot().expect("snapshot").profile_name,
            "Local"
        );
        assert_eq!(
            discover.try_recv().expect("discover subscription").topic,
            SnapshotTopic::Board
        );

        let second = Arc::new(snapshot("Local"));
        assert_eq!(hub.publish_snapshot(second, &[SnapshotTopic::Discover]), 1);
        assert!(board.try_recv().is_none());
        assert_eq!(
            discover.try_recv().expect("discover event").topic,
            SnapshotTopic::Discover
        );
    }

    #[test]
    fn queued_snapshots_coalesce_per_topic_but_notices_keep_order() {
        let hub = EventHub::new();
        let mut subscription = hub.subscribe(TopicFilter::all());
        hub.publish_snapshot(Arc::new(snapshot("first")), &[SnapshotTopic::Board]);
        hub.publish_notice(SnapshotTopic::Board, "notice");
        hub.publish_snapshot(Arc::new(snapshot("second")), &[SnapshotTopic::Board]);

        // Notice is ahead of the second snapshot and the stale snapshot was
        // replaced, so the subscriber sees the notice and the latest state.
        let first = subscription.try_recv().expect("notice event");
        assert_eq!(first.notice(), Some("notice"));
        let second = subscription.try_recv().expect("snapshot event");
        assert_eq!(second.snapshot().expect("snapshot").profile_name, "second");
        assert!(subscription.try_recv().is_none());
    }

    #[test]
    fn dropping_subscription_unsubscribes() {
        let hub = EventHub::new();
        let subscription = hub.subscribe(TopicFilter::all());
        assert_eq!(hub.subscriber_count(), 1);
        drop(subscription);
        assert_eq!(hub.subscriber_count(), 0);
        assert_eq!(
            hub.publish_snapshot(Arc::new(snapshot("Local")), &[SnapshotTopic::Board]),
            0
        );
    }

    #[test]
    fn notices_use_topic_filters_and_monotonic_sequences() {
        let hub = EventHub::new();
        let mut search = hub.subscribe(TopicFilter::only([SnapshotTopic::Search]));
        assert_eq!(hub.publish_notice(SnapshotTopic::Board, "ignored"), 0);
        assert_eq!(hub.publish_notice(SnapshotTopic::Search, "first"), 1);
        assert_eq!(hub.publish_notice(SnapshotTopic::Search, "second"), 1);
        let first = search.try_recv().expect("first notice");
        assert_eq!(first.notice(), Some("first"));
        let second = search.try_recv().expect("second notice");
        assert!(second.sequence > first.sequence);
        assert_eq!(second.notice(), Some("second"));
    }

    #[tokio::test]
    async fn closing_hub_ends_pending_receivers() {
        let hub = EventHub::new();
        let mut subscription = hub.subscribe(TopicFilter::all());
        hub.close();
        assert!(hub.is_closed());
        assert_eq!(hub.subscriber_count(), 0);
        assert_eq!(hub.publish_notice(SnapshotTopic::Board, "late"), 0);
        assert!(subscription.recv().await.is_none());
    }

    #[tokio::test]
    async fn async_receiver_wakes_on_publish() {
        let hub = EventHub::new();
        let mut subscription = hub.subscribe(TopicFilter::only([SnapshotTopic::Details]));
        let publisher = Arc::clone(&hub);
        tokio::spawn(async move {
            tokio::task::yield_now().await;
            publisher.publish_notice(SnapshotTopic::Details, "ready");
        });
        let event = tokio::time::timeout(std::time::Duration::from_secs(2), subscription.recv())
            .await
            .expect("timeout")
            .expect("event");
        assert_eq!(event.notice(), Some("ready"));
    }
}
