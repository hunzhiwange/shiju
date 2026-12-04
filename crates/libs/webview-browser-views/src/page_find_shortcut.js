(() => {
  const mac = navigator.platform.startsWith('Mac');
  window.addEventListener('keydown', (event) => {
    if (!event.isTrusted || event.isComposing || event.altKey || event.shiftKey ||
        event.key.toLowerCase() !== 'f' ||
        (mac ? (!event.metaKey || event.ctrlKey) : (!event.ctrlKey || event.metaKey))) {
      return;
    }
    event.preventDefault();
    event.stopImmediatePropagation();
    if (!event.repeat) window.ipc?.postMessage('{"type":"open_page_find"}');
  }, true);
})();
