// Execução paralela de medições independentes com ordem preservada (WP2.1).
// Pool limitado (`clamp(2, 8)`) para não saturar discos/CPU em varrimentos
// simultâneos; resultados voltam pela posição original do pedido.

use std::collections::VecDeque;
use std::sync::Mutex;

/// Mapeia `0..count` em paralelo e devolve os resultados pela ordem original.
pub(crate) fn map_ordered<T, F>(count: usize, f: F) -> Vec<T>
where
    T: Send,
    F: Fn(usize) -> T + Sync,
{
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![f(0)];
    }
    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(2, 8)
        .min(count);
    let queue = Mutex::new((0..count).collect::<VecDeque<_>>());
    let results: Vec<Mutex<Option<T>>> = (0..count).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                let next = queue.lock().ok().and_then(|mut queue| queue.pop_front());
                let Some(index) = next else { break };
                let value = f(index);
                if let Ok(mut slot) = results[index].lock() {
                    *slot = Some(value);
                }
            });
        }
    });
    results
        .into_iter()
        .enumerate()
        .map(|(index, slot)| {
            slot.into_inner()
                .ok()
                .flatten()
                .unwrap_or_else(|| f(index))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::map_ordered;

    #[test]
    fn preserves_input_order_even_when_workers_finish_out_of_order() {
        use std::time::Duration;
        let values = map_ordered(8, |index| {
            if index == 0 {
                std::thread::sleep(Duration::from_millis(30));
            }
            index * 2
        });
        assert_eq!(values, vec![0, 2, 4, 6, 8, 10, 12, 14]);
        assert!(map_ordered(0, |index| index).is_empty());
        assert_eq!(map_ordered(1, |index| index + 7), vec![7]);
    }
}
