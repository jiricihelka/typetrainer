//! A textbook quicksort, sorting a mutable slice in place.

/// Sorts `values` in place, rearranging around a pivot and recursing
/// into both halves.
pub fn quicksort<T: Ord>(values: &mut [T]) {
    if values.len() < 2 {
        return;
    }
    let pivot_index = partition(values);
    let (low, rest) = values.split_at_mut(pivot_index);
    quicksort(low);
    quicksort(&mut rest[1..]);
}

/// Rearranges the slice around its last element and returns the final
/// index of that pivot.
fn partition<T: Ord>(values: &mut [T]) -> usize {
    let last = values.len() - 1;
    let (head, tail) = values.split_at_mut(last);
    let pivot = &tail[0];
    let mut store = 0;
    for scan in 0..head.len() {
        if head[scan] < *pivot {
            head.swap(scan, store);
            store += 1;
        }
    }
    values.swap(last, store);
    store
}
