(function () {
  window.GX = window.GX || {};

  const s = (d, extra) =>
    `<svg width="${d || 14}" height="${d || 14}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" ${extra || ""}>`;

  const icons = {
    mark:
      s(15) +
      '<circle cx="4" cy="11.5" r="1.9"/><circle cx="12" cy="11.5" r="1.9"/><circle cx="8" cy="4" r="1.9"/><path d="M5.5 10 7.2 5.7M10.5 10 8.8 5.7M6 11.5h4"/></svg>',
    refresh:
      s(14) +
      '<path d="M13.5 8a5.5 5.5 0 1 1-1.9-4.2"/><path d="M13.5 2.2v3.2h-3.2"/></svg>',
    sync:
      s(13) +
      '<path d="M2.5 8a5.5 5.5 0 0 1 9.4-3.9"/><path d="M13.5 8a5.5 5.5 0 0 1-9.4 3.9"/><path d="M12 1.8v2.6h-2.6M4 14.2v-2.6h2.6"/></svg>',
    gear:
      s(13, 'stroke-width="1.35"') +
      '<circle cx="8" cy="8" r="2.1"/><path d="M6.8 2h2.4l.4 1.6a4.7 4.7 0 0 1 1.1.5l1.4-.9 1.7 1.7-.9 1.4c.2.4.4.7.5 1.1L15 7.8v2.4l-1.6.4a4.7 4.7 0 0 1-.5 1.1l.9 1.4-1.7 1.7-1.4-.9a4.7 4.7 0 0 1-1.1.5L9.2 14H6.8l-.4-1.6a4.7 4.7 0 0 1-1.1-.5l-1.4.9-1.7-1.7.9-1.4a4.7 4.7 0 0 1-.5-1.1L1 10.2V7.8l1.6-.4c.1-.4.3-.7.5-1.1l-.9-1.4 1.7-1.7 1.4.9c.4-.2.7-.4 1.1-.5z"/></svg>',
    power:
      s(13) +
      '<path d="M8 2v6"/><path d="M12.5 4.5a6 6 0 1 1-9 0"/></svg>',
    back:
      s(14, 'stroke-width="1.7"') + '<path d="M10 3.5 5.5 8l4.5 4.5"/></svg>',
    warn:
      s(14) +
      '<path d="M8 5v4"/><circle cx="8" cy="11.4" r=".9" fill="currentColor" stroke="none"/><path d="M8 1.8 14.4 13H1.6z"/></svg>',
    folder:
      s(12) +
      '<path d="M1.8 4.2h4l1.2 1.6h7.2v6.6a1 1 0 0 1-1 1H2.8a1 1 0 0 1-1-1z"/></svg>',
    external:
      s(11, 'stroke-width="1.5"') +
      '<path d="M6.5 3.5H3.2a1 1 0 0 0-1 1v8.3a1 1 0 0 0 1 1h8.3a1 1 0 0 0 1-1V9.5"/><path d="M9.5 2.2h4.3v4.3M13.8 2.2 7.5 8.5"/></svg>',
    stop:
      s(10, 'fill="currentColor" stroke="none"') +
      '<rect x="3.5" y="3.5" width="9" height="9" rx="1.6"/></svg>',
  };

  GX.icon = (name) => icons[name] || "";
})();
