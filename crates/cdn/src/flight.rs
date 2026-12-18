use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use axum::body::Bytes;
use tokio::sync::OnceCell;

use crate::Error;

/// Locks `mutex`, ignoring a poisoning.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) type Flight = Arc<OnceCell<Result<Bytes, Arc<Error>>>>;

/// Removes a finished flight once its last waiter leaves, whether it got
/// the outcome or its request was dropped.
pub(crate) struct FlightGuard<'a> {
    flights: &'a Mutex<HashMap<String, Flight>>,
    key: String,
    flight: Flight,
}

impl<'a> FlightGuard<'a> {
    /// Joins the flight of `key`, starting it if there is none.
    pub(crate) fn join(flights: &'a Mutex<HashMap<String, Flight>>, key: String) -> Self {
        let flight = locked(flights).entry(key.clone()).or_default().clone();
        Self {
            flights,
            key,
            flight,
        }
    }

    /// The outcome of `produce`, run once for all the waiters of the flight.
    pub(crate) async fn outcome<F>(&self, produce: F) -> Result<Bytes, Arc<Error>>
    where
        F: Future<Output = Result<Bytes, Error>>,
    {
        self.flight
            .get_or_init(|| async { produce.await.map_err(Arc::new) })
            .await
            .clone()
    }
}

impl Drop for FlightGuard<'_> {
    fn drop(&mut self) {
        let mut flights = locked(self.flights);
        // The map and this guard hold it: no other waiter is left.
        if Arc::strong_count(&self.flight) <= 2
            && flights
                .get(&self.key)
                .is_some_and(|flight| Arc::ptr_eq(flight, &self.flight))
        {
            flights.remove(&self.key);
        }
    }
}
