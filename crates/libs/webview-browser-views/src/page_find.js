(() => {
  if (window !== window.top) return;

  let text = '';
  let revision = 0;
  let matches = [];
  let current = 0;
  let open = false;
  let refreshTimer;
  const decorations = new Map();
  const observed = new Map();
  const passiveCapture = { capture: true, passive: true };
  const highlightName = 'shiju-page-find';
  const activeName = 'shiju-page-find-current';

  function report() {
    window.ipc?.postMessage(JSON.stringify({
      type: 'page_find_result', revision, current: matches.length ? current + 1 : 0,
      total: matches.length,
    }));
  }

  function search(doc, pattern, documents) {
    if (!doc?.body) return;
    documents.add(doc);
    const view = doc.defaultView;
    let parts = [];
    let length = 0;

    function flush() {
      if (!parts.length) return;
      let partIndex = 0;
      for (const match of parts.map(({ node }) => node.data).join('').matchAll(pattern)) {
        const end = match.index + match[0].length;
        while (parts[partIndex].end <= match.index) partIndex++;
        const first = parts[partIndex];
        while (parts[partIndex].end < end) partIndex++;
        const last = parts[partIndex];
        const range = doc.createRange();
        range.setStart(first.node, match.index - first.start);
        range.setEnd(last.node, end - last.start);
        if (Array.from(range.getClientRects()).some((rect) => rect.width > 0 && rect.height > 0)) {
          matches.push(range);
        }
      }
      parts = [];
      length = 0;
    }

    function visit(node) {
      if (node.nodeType === 3) {
        if (node.length) {
          parts.push({ node, start: length, end: length + node.length });
          length += node.length;
        }
        return;
      }
      if (node.nodeType !== 1 || /^(script|style|noscript|textarea|select)$/i.test(node.localName)) return;
      const style = view.getComputedStyle(node);
      if (style.display === 'none' || style.contentVisibility === 'hidden' || style.opacity === '0') return;
      const boundary = style.display !== 'inline' && style.display !== 'contents';
      if (boundary || node.localName === 'br') flush();
      if (node.localName === 'iframe' || node.localName === 'frame') {
        if (style.visibility === 'visible') search(node.contentDocument, pattern, documents);
      } else {
        for (const child of node.childNodes) {
          if (child.nodeType !== 3 || style.visibility === 'visible') visit(child);
        }
      }
      if (boundary) flush();
    }

    visit(doc.body);
    flush();
  }

  function refreshSoon() {
    clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => rebuild(false), 100);
  }

  function observe(documents) {
    for (const [doc, observer] of observed) {
      if (documents.has(doc)) continue;
      observer.disconnect();
      doc.removeEventListener('load', refreshSoon, true);
      observed.delete(doc);
    }
    for (const doc of documents) {
      if (observed.has(doc)) continue;
      const observer = new MutationObserver(refreshSoon);
      observer.observe(doc.documentElement, {
        childList: true, subtree: true, characterData: true, attributes: true,
        attributeFilter: ['class', 'style', 'hidden', 'open', 'src'],
      });
      doc.addEventListener('load', refreshSoon, true);
      observed.set(doc, observer);
    }
  }

  function makeDecoration(doc) {
    const view = doc.defaultView;
    const highlights = view.CSS?.highlights;
    if (typeof highlights?.set === 'function' && typeof view.Highlight?.prototype.add === 'function' &&
        typeof view.CSSStyleSheet?.prototype.replaceSync === 'function' && doc.adoptedStyleSheets) {
      const Highlight = view.Highlight;
      const sheet = new view.CSSStyleSheet();
      sheet.replaceSync(`::highlight(${highlightName}) { background: #ffe368; color: #191400; }
        ::highlight(${activeName}) { background: #ff963d; color: #191400; }`);
      doc.adoptedStyleSheets = [...doc.adoptedStyleSheets, sheet];
      return {
        paint(ranges, selected) {
          const all = new Highlight();
          for (const range of ranges) {
            if (range !== selected) all.add(range);
          }
          highlights.set(highlightName, all);
          if (selected) highlights.set(activeName, new Highlight(selected));
          else highlights.delete(activeName);
        },
        remove() {
          highlights.delete(highlightName);
          highlights.delete(activeName);
          doc.adoptedStyleSheets = doc.adoptedStyleSheets.filter((style) => style !== sheet);
        },
      };
    }

    // Older WebKit can draw the visible ranges without wrapping or replacing page text.
    const overlay = doc.createElement('div');
    overlay.setAttribute('aria-hidden', 'true');
    overlay.style.cssText = 'all:initial!important;position:fixed!important;inset:0!important;' +
      'pointer-events:none!important;z-index:2147483647!important';
    const layer = overlay.attachShadow({ mode: 'closed' });
    doc.documentElement.append(overlay);
    let renderFrame;
    let ranges = [];
    let selected;
    function schedule() {
      view.cancelAnimationFrame(renderFrame);
      renderFrame = view.requestAnimationFrame(() => {
        const fragment = doc.createDocumentFragment();
        for (const range of ranges) {
          for (const rect of range.getClientRects()) {
            if (rect.bottom <= 0 || rect.top >= view.innerHeight ||
                rect.right <= 0 || rect.left >= view.innerWidth) continue;
            const mark = doc.createElement('span');
            const color = range === selected ? '#ff963d' : '#ffe368';
            mark.style.cssText = `position:fixed;pointer-events:none;mix-blend-mode:multiply;
              left:${rect.left}px;top:${rect.top}px;width:${rect.width}px;height:${rect.height}px;
              background:${color};opacity:.65`;
            fragment.append(mark);
          }
        }
        layer.replaceChildren(fragment);
      });
    }
    view.addEventListener('scroll', schedule, passiveCapture);
    view.addEventListener('resize', schedule, passiveCapture);
    return {
      paint(nextRanges, nextSelected) {
        ranges = nextRanges;
        selected = nextSelected;
        schedule();
      },
      remove() {
        if (doc.defaultView) {
          view.cancelAnimationFrame(renderFrame);
          view.removeEventListener('scroll', schedule, true);
          view.removeEventListener('resize', schedule, true);
        }
        overlay.remove();
      },
    };
  }

  function paint(scroll) {
    const selected = matches[current];
    if (scroll && selected) {
      const parent = selected.startContainer.parentElement;
      for (let view = parent.ownerDocument.defaultView; view.frameElement; view = view.parent) {
        view.frameElement.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      }
      parent.scrollIntoView({ block: 'center', inline: 'nearest' });
      const view = parent.ownerDocument.defaultView;
      const rect = selected.getBoundingClientRect();
      if (rect.top < 0 || rect.bottom > view.innerHeight) {
        view.scrollBy(0, rect.top - view.innerHeight / 2);
      }
    }
    const byDocument = new Map();
    for (const range of matches) {
      const doc = range.startContainer.ownerDocument;
      if (!byDocument.has(doc)) byDocument.set(doc, []);
      byDocument.get(doc).push(range);
    }
    for (const [doc, decoration] of decorations) {
      if (byDocument.has(doc)) continue;
      decoration.remove();
      decorations.delete(doc);
    }
    for (const [doc, ranges] of byDocument) {
      if (!decorations.has(doc)) decorations.set(doc, makeDecoration(doc));
      decorations.get(doc).paint(ranges, selected);
    }
    report();
  }

  function rebuild(reset) {
    const previous = matches[current];
    matches = [];
    const documents = new Set();
    if (text) {
      const pattern = text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s+');
      search(document, new RegExp(pattern, 'giu'), documents);
    }
    observe(documents);
    if (reset) {
      current = 0;
    } else {
      const kept = matches.findIndex((range) =>
        range.startContainer === previous?.startContainer && range.startOffset === previous.startOffset);
      current = kept >= 0 ? kept : Math.min(current, Math.max(0, matches.length - 1));
    }
    paint(reset);
  }

  window.ShijuPageFind = {
    query(value, nextRevision) {
      open = true;
      clearTimeout(refreshTimer);
      text = value;
      revision = nextRevision;
      rebuild(true);
    },
    step(backwards) {
      if (!matches.length) return;
      current = (current + (backwards ? -1 : 1) + matches.length) % matches.length;
      paint(true);
    },
    clear() {
      open = false;
      text = '';
      clearTimeout(refreshTimer);
      rebuild(true);
    },
  };

  window.addEventListener('keydown', (event) => {
    if (open && event.isTrusted && !event.isComposing && event.key === 'Escape') {
      event.preventDefault();
      event.stopImmediatePropagation();
      window.ipc?.postMessage('{"type":"close_page_find"}');
    }
  }, true);
})();
