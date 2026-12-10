// Run by both harnesses first thing when a template page has loaded, before
// the client's own load handler: wraps the template's update/play/next/stop
// so every call and its arguments are kept in window.__casparCalls.
(function () {
  if (window.__casparCalls) return;
  window.__casparCalls = [];
  ['update', 'play', 'next', 'stop'].forEach(function (name) {
    var f = window[name];
    if (typeof f !== 'function') return;
    var w = function () {
      window.__casparCalls.push({ fn: name, args: Array.prototype.map.call(arguments, function (a) {
        return typeof a === 'string' ? a : '<' + typeof a + '> ' + String(a); }) });
      return f.apply(this, arguments);
    };
    Object.keys(f).forEach(function (k) { w[k] = f[k]; });
    window[name] = w;
  });
})();
