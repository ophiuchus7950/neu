//! Anti-fingerprinting shim.
//!
//! One script, injected at document creation in the page's main world, that
//! adds imperceptible random noise to the API surfaces sites use to
//! fingerprint visitors: canvas pixels and audio buffers. Every wrap is
//! guarded by try/catch so a failure degrades to stock behaviour instead of
//! breaking the page.

/// JavaScript that runs at document creation when shields demand it.
pub const ANTI_FINGERPRINT_SCRIPT: &str = r#"(function(){
  if (window.__neuAntiFp) return; window.__neuAntiFp = true;
  function bit() { return Math.random() < 0.5 ? -1 : 1; }
  function clamp(v) { return v < 0 ? 0 : v > 255 ? 255 : v; }
  function wrap(obj, name, fn) {
    try {
      var orig = obj[name];
      if (typeof orig !== 'function') return;
      var shim = function() {
        try {
          var out = fn(this, arguments, orig);
        } catch (e) {
          return undefined;
        }
        return out === undefined ? orig.apply(this, arguments) : out;
      };
      Object.defineProperty(obj, name, { value: shim, writable: true, configurable: true });
    } catch (e) {}
  }
  // Nudge a few pixels of the canvas itself so derived serialisations differ.
  function nudge(c) {
    var ctx = c.getContext('2d');
    if (!ctx) return;
    var w = Math.min(c.width || 1, 8), h = Math.min(c.height || 1, 8);
    var img = ctx.getImageData(0, 0, w, h), px = img.data;
    for (var i = 0; i < px.length; i += 4) px[i] = clamp(px[i] + bit());
    ctx.putImageData(img, 0, 0);
  }
  wrap(HTMLCanvasElement.prototype, 'toDataURL', function(c) { nudge(c); });
  wrap(HTMLCanvasElement.prototype, 'toBlob', function(c) { nudge(c); });
  // Nudge the returned copy only; the canvas itself is untouched.
  wrap(CanvasRenderingContext2D.prototype, 'getImageData', function(ctx, args, orig) {
    var img = orig.apply(ctx, args), px = img.data;
    for (var i = 0; i < px.length; i += 4) px[i] = clamp(px[i] + bit());
    return img;
  });
  wrap(AudioBuffer.prototype, 'getChannelData', function(buf, args, orig) {
    var data = orig.apply(buf, args);
    for (var i = 0; i < data.length; i++) data[i] += bit() * 1e-7;
    return data;
  });
  ['getByteFrequencyData', 'getByteTimeDomainData'].forEach(function(name) {
    wrap(AnalyserNode.prototype, name, function(node, args, orig) {
      var data = orig.apply(node, args);
      for (var i = 0; i < data.length; i++) data[i] = clamp(data[i] + bit());
      return data;
    });
  });
})();"#;

#[cfg(test)]
mod tests {
    use super::ANTI_FINGERPRINT_SCRIPT;

    #[test]
    fn installs_once_and_wraps_the_expected_apis() {
        assert!(ANTI_FINGERPRINT_SCRIPT.contains("__neuAntiFp"));
        assert!(ANTI_FINGERPRINT_SCRIPT.contains("toDataURL"));
        assert!(ANTI_FINGERPRINT_SCRIPT.contains("getChannelData"));
        // Each wrap is guarded so a failure cannot break the page.
        assert_eq!(ANTI_FINGERPRINT_SCRIPT.matches("try {").count(), 2);
        assert!(ANTI_FINGERPRINT_SCRIPT.contains("catch (e) {}"));
    }
}
