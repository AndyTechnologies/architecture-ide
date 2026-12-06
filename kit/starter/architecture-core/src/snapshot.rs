use crate::graph::{GraphError, GraphSnapshot};

/// La publicación sustituye el último snapshot solo después de validarlo.
/// No persiste en disco; demuestra el punto de commit atómico del modelo.
#[derive(Debug, Default)]
pub struct SnapshotStore {
    current: Option<GraphSnapshot>,
}

impl SnapshotStore {
    pub fn new() -> Self { Self::default() }

    pub fn current(&self) -> Option<&GraphSnapshot> { self.current.as_ref() }

    pub fn publish(&mut self, candidate: GraphSnapshot, expected_previous: Option<u64>) -> Result<(), GraphError> {
        candidate.validate()?;
        let actual = self.current.as_ref().map(|x| x.revision);
        if actual != expected_previous { return Err(GraphError::StaleRevision); }
        let next = match actual {
            Some(n) => n.checked_add(1).ok_or(GraphError::InvalidRevision)?,
            None => 1,
        };
        if candidate.revision != next { return Err(GraphError::InvalidRevision); }
        self.current = Some(candidate);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_obsoleto_no_reemplaza_el_publicado() {
        let mut store = SnapshotStore::new();
        store.publish(GraphSnapshot::new(1), None).unwrap();
        assert_eq!(store.publish(GraphSnapshot::new(2), None), Err(GraphError::StaleRevision));
        assert_eq!(store.current().unwrap().revision, 1);
    }

    #[test]
    fn revisiones_avanzan_sin_saltos() {
        let mut store = SnapshotStore::new();
        store.publish(GraphSnapshot::new(1), None).unwrap();
        store.publish(GraphSnapshot::new(2), Some(1)).unwrap();
        assert_eq!(store.current().unwrap().revision, 2);
    }
}
