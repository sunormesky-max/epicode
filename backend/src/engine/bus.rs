use tokio::sync::broadcast;

use crate::domain::tetra::TetraId;

/// Events flowing through the engine bus.
#[derive(Debug, Clone)]
pub enum EngineEvent {
    TetrahedronCreated(TetraId),
    TetrahedronRemoved(TetraId),
    Shutdown,
}

pub type EventSender = broadcast::Sender<EngineEvent>;
pub type EventReceiver = broadcast::Receiver<EngineEvent>;

/// The event bus connects the engine's scheduler loop with the gateway.
pub struct EventBus {
    tx: EventSender,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self { tx }
    }

    pub fn subscribe(&self) -> EventReceiver {
        self.tx.subscribe()
    }

    pub fn publish(&self, event: EngineEvent) {
        let _ = self.tx.send(event);
    }

    pub fn sender(&self) -> EventSender {
        self.tx.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn all_receivers_get_event() {
        let bus = EventBus::new(16);
        let mut rx1 = bus.subscribe();
        let mut rx2 = bus.subscribe();
        let mut rx3 = bus.subscribe();

        bus.publish(EngineEvent::Shutdown);

        assert!(rx1.try_recv().is_ok());
        assert!(rx2.try_recv().is_ok());
        assert!(rx3.try_recv().is_ok());
    }

    #[tokio::test]
    async fn multiple_events_in_order() {
        let bus = EventBus::new(16);
        let mut rx = bus.subscribe();

        bus.publish(EngineEvent::TetrahedronCreated(7));
        bus.publish(EngineEvent::Shutdown);

        match rx.try_recv().unwrap() {
            EngineEvent::TetrahedronCreated(id) => assert_eq!(id, 7),
            _ => panic!("expected TetrahedronCreated"),
        }
        match rx.try_recv().unwrap() {
            EngineEvent::Shutdown => {}
            _ => panic!("expected Shutdown"),
        }
    }
}
