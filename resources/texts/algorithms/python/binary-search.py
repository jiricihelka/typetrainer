"""Iterative binary search over a sorted list.

Both loops keep an explicit half-open or closed invariant, which is
the whole trick: get the invariant right and the rest follows.
"""


def binary_search(items, target):
    """Return an index where items[index] == target, or -1 if absent.

    Invariant: if target occurs in items, it occurs within [lo, hi].
    """
    lo, hi = 0, len(items) - 1
    while lo <= hi:
        mid = (lo + hi) // 2  # floor division keeps mid a valid index
        if items[mid] == target:
            return mid
        if items[mid] < target:
            lo = mid + 1  # discard the left half, mid included
        else:
            hi = mid - 1  # discard the right half
    return -1


def bisect_left(items, target):
    """Return the first index whose value is >= target, len(items) if none.

    Invariant: the answer lies in [lo, hi); the loop ends when it is
    the only candidate left.
    """
    lo, hi = 0, len(items)
    while lo < hi:
        mid = (lo + hi) // 2
        if items[mid] < target:
            lo = mid + 1
        else:
            hi = mid
    return lo


if __name__ == "__main__":
    primes = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31]
    assert binary_search(primes, 13) == 5
    assert binary_search(primes, 2) == 0
    assert binary_search(primes, 31) == 10
    assert binary_search(primes, 6) == -1
    assert binary_search([], 1) == -1
    assert bisect_left(primes, 20) == 9
    assert bisect_left(primes, 2) == 0
    print("all assertions passed")
