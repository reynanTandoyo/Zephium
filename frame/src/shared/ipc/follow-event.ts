type Source<T> = {
  listen: (listener: (event: { payload: T }) => void) => Promise<() => void>;
};

/** Runs `run` for each event of `source`; returns how to stop, also before the
 *  listener is in place. */
export function followEvent<T>(source: () => Source<T>, run: (payload: T) => void): () => void {
  let stop: (() => void) | null = null;
  let done = false;
  void Promise.resolve()
    .then(() => source().listen((event) => run(event.payload)))
    .then((unlisten) => {
      if (done) unlisten();
      else stop = unlisten;
    })
    // No window to listen on: a list is still read when it is loaded.
    .catch(() => {});
  return () => {
    done = true;
    stop?.();
  };
}
