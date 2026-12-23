//! Bounded, deterministic parallel mapping for independent provider tasks.
//!
//! Results are returned in the same order as the input items, and small
//! batches run on the caller thread without spawning workers.

/// Maximum worker threads used for network-bound provider lookups.
const MAX_WORKERS: usize = 4;

/// Maps `items` with at most [`MAX_WORKERS`] threads, preserving order.
pub(crate) fn map<T, R, F>(items: &[T], operation: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(usize, &T) -> R + Sync,
{
    if items.len() <= 1 {
        return items
            .iter()
            .enumerate()
            .map(|(index, item)| operation(index, item))
            .collect();
    }
    let worker_count = items.len().min(MAX_WORKERS);
    let chunk_size = items.len().div_ceil(worker_count);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(chunk_size)
            .enumerate()
            .map(|(chunk_index, chunk)| {
                let operation = &operation;
                let base = chunk_index * chunk_size;
                scope.spawn(move || {
                    chunk
                        .iter()
                        .enumerate()
                        .map(|(offset, item)| operation(base + offset, item))
                        .collect::<Vec<R>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::map;

    #[test]
    fn preserves_order_and_indexes() {
        let items: Vec<u32> = (0..10).collect();
        let results = map(&items, |index, value| (index, *value * 2));
        assert_eq!(
            results,
            items
                .iter()
                .map(|value| (*value as usize, *value * 2))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            map::<u32, u32, _>(&[], |_, value| *value),
            Vec::<u32>::new()
        );
        assert_eq!(map(&[7u32], |_, value| *value), vec![7]);
    }
}
