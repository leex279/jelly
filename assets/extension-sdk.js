(() => {
  let port, context;
  let next = 0;
  const waiting = new Map(), listeners = new Set();
  let resolveReady;
  const ready = new Promise(resolve => { resolveReady = resolve; });
  addEventListener("message", function connect(event) {
    if (event.source !== parent || event.data?.type !== "jelly-extension:connect" || !event.ports[0] || port) return;
    port = event.ports[0];
    context = Object.freeze(event.data.context);
    document.documentElement.style.colorScheme = context.theme;
    port.onmessage = ({ data }) => {
      if (data.theme) {
        context = Object.freeze({...context, theme:data.theme});
        document.documentElement.style.colorScheme = data.theme;
      } else if (data.event) {
        for (const fn of listeners) fn(data.event);
      } else {
        const request = waiting.get(data.id);
        if (!request) return;
        waiting.delete(data.id);
        if (data.error) request.reject(Error(data.error));
        else request.resolve(data.value);
      }
    };
    resolveReady(context);
  });
  async function call(method, ...args) {
    await ready;
    return new Promise((resolve, reject) => {
      const id = ++next;
      waiting.set(id, { resolve, reject });
      port.postMessage({ id, method, args });
    });
  }
  window.jelly = Object.freeze({
    ready,
    get context() { return context; },
    jellies: Object.freeze({
      list: () => call("list"),
      read: name => call("read", name),
      invoke: (name, verb, args = {}) => call("invoke", name, verb, args),
      create: options => call("create", options)
    }),
    storage: Object.freeze({
      get: () => call("storage.get"),
      set: value => call("storage.set", value)
    }),
    jobs: Object.freeze({
      list: () => call("jobs.list"),
      run: (job, name) => call("jobs.run", job, name),
      get: id => call("jobs.get", id),
      cancel: id => call("jobs.cancel", id)
    }),
    media: Object.freeze({
      list: name => call("media.list", name),
      read: (name, file) => call("media.read", name, file),
      upload: (name, file, bytes) => call("media.upload", name, file, bytes)
    }),
    navigation: Object.freeze({ open: name => call("open", name) }),
    events(fn) { listeners.add(fn); return () => listeners.delete(fn); }
  });
  parent.postMessage({ type: "jelly-extension:ready" }, "*");
})();
