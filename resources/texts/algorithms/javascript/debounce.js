// Trailing-edge debounce: collapse a burst of calls into one.
//
// Each call resets the waiting window; fn runs only after the caller
// has gone quiet for delayMs, receiving the arguments of the LAST call
// of the burst and the `this` of that call.

function debounce(fn, delayMs) {
  let timerId = null;

  function debounced(...args) {
    if (timerId !== null) {
      clearTimeout(timerId);
    }
    timerId = setTimeout(() => {
      // The arrow inherits `this` from debounced, so the delayed
      // invocation sees the same receiver as the triggering call.
      timerId = null;
      fn.apply(this, args);
    }, delayMs);
  }

  // Drop a pending invocation, e.g. when a view is torn down.
  debounced.cancel = function () {
    if (timerId !== null) {
      clearTimeout(timerId);
      timerId = null;
    }
  };

  return debounced;
}

// The classic use is a search box that fetches only when typing pauses:
//
//   const onInput = debounce((event) => search(event.target.value), 250);
//   input.addEventListener("input", onInput);

module.exports = debounce;
