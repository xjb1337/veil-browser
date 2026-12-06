use veil_core::{FingerprintConfig, NoiseMode, WebRtcMode};

/// Build an idempotent stealth script injected at `document_start` in the page MAIN world.
pub fn build_stealth_script(fp: &FingerprintConfig) -> String {
    let cfg_json = serde_json::json!({
        "seed": fp.seed,
        "platform": fp.platform,
        "languages": fp.languages,
        "screenWidth": fp.screen_width,
        "screenHeight": fp.screen_height,
        "dpr": fp.device_scale_factor,
        "hardwareConcurrency": fp.hardware_concurrency,
        "deviceMemory": fp.device_memory,
        "webglVendor": fp.webgl_vendor,
        "webglRenderer": fp.webgl_renderer,
        "canvasNoise": fp.canvas_mode == NoiseMode::Noise,
        "audioNoise": fp.audio_mode == NoiseMode::Noise,
        "rectsNoise": fp.client_rects_mode == NoiseMode::Noise,
        "webrtcDisabled": fp.webrtc_mode == WebRtcMode::Disabled,
    });

    format!(
        r#"(() => {{
  const CFG = {cfg_json};
  if (window.__veil_applied_seed === CFG.seed) return;
  try {{
    Object.defineProperty(window, '__veil_applied_seed', {{
      value: CFG.seed,
      configurable: false,
      enumerable: false,
      writable: false,
    }});
  }} catch (_) {{}}

  // Mulberry32 deterministic PRNG seeded from profile seed
  function mulberry32(a) {{
    let t = a >>> 0;
    return function () {{
      t += 0x6D2B79F5;
      let r = Math.imul(t ^ (t >>> 15), 1 | t);
      r ^= r + Math.imul(r ^ (r >>> 7), 61 | r);
      return ((r ^ (r >>> 14)) >>> 0) / 4294967296;
    }};
  }}
  const seedLow = Number(BigInt(CFG.seed) & 0xffffffffn) >>> 0;
  const seedHigh = Number((BigInt(CFG.seed) >> 32n) & 0xffffffffn) >>> 0;
  const baseSeed = (seedLow ^ seedHigh) >>> 0;

  // Native-like Function.prototype.toString cloaking
  const nativeMap = new WeakMap();
  const origToString = Function.prototype.toString;
  const wrappedToString = function toString() {{
    if (nativeMap.has(this)) {{
      return nativeMap.get(this);
    }}
    return origToString.call(this);
  }};
  nativeMap.set(wrappedToString, 'function toString() {{ [native code] }}');
  try {{
    Object.defineProperty(Function.prototype, 'toString', {{
      value: wrappedToString,
      configurable: true,
      writable: true,
    }});
  }} catch (_) {{}}

  function cloakFn(fn, name) {{
    nativeMap.set(fn, `function ${{name || fn.name || ''}}() {{ [native code] }}`);
    return fn;
  }}

  function defineGetter(proto, prop, getter) {{
    try {{
      const fn = cloakFn(getter, `get ${{prop}}`);
      Object.defineProperty(proto, prop, {{
        get: fn,
        configurable: true,
        enumerable: true,
      }});
    }} catch (_) {{}}
  }}

  // 1. Hide navigator.webdriver
  try {{
    const navProto = Object.getPrototypeOf(navigator);
    defineGetter(navProto, 'webdriver', () => undefined);
  }} catch (_) {{}}

  // 2. Hardware, platform & language traits
  const navProto = Object.getPrototypeOf(navigator);
  defineGetter(navProto, 'platform', () => CFG.platform);
  defineGetter(navProto, 'hardwareConcurrency', () => CFG.hardwareConcurrency);
  defineGetter(navProto, 'deviceMemory', () => CFG.deviceMemory);
  if (Array.isArray(CFG.languages) && CFG.languages.length > 0) {{
    const langs = Object.freeze([...CFG.languages]);
    defineGetter(navProto, 'language', () => langs[0]);
    defineGetter(navProto, 'languages', () => langs);
  }}

  // 3. Screen & DPR
  try {{
    const scrProto = Object.getPrototypeOf(screen);
    defineGetter(scrProto, 'width', () => CFG.screenWidth);
    defineGetter(scrProto, 'height', () => CFG.screenHeight);
    defineGetter(scrProto, 'availWidth', () => CFG.screenWidth);
    defineGetter(scrProto, 'availHeight', () => Math.max(400, CFG.screenHeight - 40));
    defineGetter(scrProto, 'colorDepth', () => 24);
    defineGetter(scrProto, 'pixelDepth', () => 24);
    Object.defineProperty(window, 'devicePixelRatio', {{
      get: cloakFn(() => CFG.dpr, 'get devicePixelRatio'),
      configurable: true,
    }});
  }} catch (_) {{}}

  // 4. WebGL vendor / renderer override
  function patchWebGL(ctor) {{
    if (!ctor || !ctor.prototype) return;
    const origGetParam = ctor.prototype.getParameter;
    if (typeof origGetParam !== 'function') return;
    const patched = cloakFn(function getParameter(param) {{
      if (param === 37445) return CFG.webglVendor;
      if (param === 37446) return CFG.webglRenderer;
      return origGetParam.apply(this, arguments);
    }}, 'getParameter');
    ctor.prototype.getParameter = patched;
  }}
  if (typeof WebGLRenderingContext !== 'undefined') patchWebGL(WebGLRenderingContext);
  if (typeof WebGL2RenderingContext !== 'undefined') patchWebGL(WebGL2RenderingContext);

  // 5. Deterministic Canvas 2D noise on readback only
  if (CFG.canvasNoise && typeof HTMLCanvasElement !== 'undefined') {{
    const origGetImageData = CanvasRenderingContext2D.prototype.getImageData;
    const origToDataURL = HTMLCanvasElement.prototype.toDataURL;
    const origToBlob = HTMLCanvasElement.prototype.toBlob;

    function applyPixelJitter(data, width, height) {{
      const prng = mulberry32((baseSeed ^ (width * 73856093) ^ (height * 19349663)) >>> 0);
      const len = data.length;
      const step = Math.max(4, Math.floor(len / 64) & ~3);
      for (let i = 0; i < len; i += step) {{
        const channel = Math.floor(prng() * 3);
        const delta = prng() > 0.5 ? 1 : -1;
        const idx = i + channel;
        if (idx < len) {{
          data[idx] = Math.max(0, Math.min(255, data[idx] + delta));
        }}
      }}
    }}

    CanvasRenderingContext2D.prototype.getImageData = cloakFn(function getImageData(sx, sy, sw, sh) {{
      const img = origGetImageData.apply(this, arguments);
      try {{
        applyPixelJitter(img.data, img.width, img.height);
      }} catch (_) {{}}
      return img;
    }}, 'getImageData');

    function cloneNoisyCanvas(src) {{
      const copy = document.createElement('canvas');
      copy.width = src.width;
      copy.height = src.height;
      const ctx = copy.getContext('2d');
      if (!ctx || src.width === 0 || src.height === 0) return src;
      ctx.drawImage(src, 0, 0);
      const img = origGetImageData.call(ctx, 0, 0, copy.width, copy.height);
      applyPixelJitter(img.data, copy.width, copy.height);
      ctx.putImageData(img, 0, 0);
      return copy;
    }}

    HTMLCanvasElement.prototype.toDataURL = cloakFn(function toDataURL() {{
      try {{
        const ctx = this.getContext('2d');
        if (ctx) {{
          const copy = cloneNoisyCanvas(this);
          return origToDataURL.apply(copy, arguments);
        }}
      }} catch (_) {{}}
      return origToDataURL.apply(this, arguments);
    }}, 'toDataURL');

    HTMLCanvasElement.prototype.toBlob = cloakFn(function toBlob(callback) {{
      try {{
        const ctx = this.getContext('2d');
        if (ctx) {{
          const copy = cloneNoisyCanvas(this);
          return origToBlob.apply(copy, arguments);
        }}
      }} catch (_) {{}}
      return origToBlob.apply(this, arguments);
    }}, 'toBlob');
  }}

  // 6. Deterministic AudioContext noise
  if (CFG.audioNoise && typeof AudioBuffer !== 'undefined') {{
    const origGetChannelData = AudioBuffer.prototype.getChannelData;
    const processed = new WeakSet();
    AudioBuffer.prototype.getChannelData = cloakFn(function getChannelData(channel) {{
      const buf = origGetChannelData.apply(this, arguments);
      if (!processed.has(buf)) {{
        processed.add(buf);
        const prng = mulberry32((baseSeed ^ (this.length * 2654435761) ^ (channel + 1)) >>> 0);
        const stride = Math.max(1, Math.floor(buf.length / 32));
        for (let i = 0; i < buf.length; i += stride) {{
          buf[i] = buf[i] + (prng() - 0.5) * 1e-7;
        }}
      }}
      return buf;
    }}, 'getChannelData');
  }}

  // 7. Deterministic ClientRects sub-pixel jitter
  if (CFG.rectsNoise && typeof Element !== 'undefined') {{
    const origGetRect = Element.prototype.getBoundingClientRect;
    const rectPrng = mulberry32((baseSeed ^ 0x9e3779b9) >>> 0);
    const jitter = (rectPrng() - 0.5) * 0.0002;
    Element.prototype.getBoundingClientRect = cloakFn(function getBoundingClientRect() {{
      const r = origGetRect.apply(this, arguments);
      if (typeof DOMRect !== 'undefined') {{
        return new DOMRect(r.x + jitter, r.y + jitter, r.width, r.height);
      }}
      return r;
    }}, 'getBoundingClientRect');
  }}

  // 8. WebRTC leak guard when disabled
  if (CFG.webrtcDisabled) {{
    try {{
      const blocked = function RTCPeerConnection() {{
        throw new DOMException('WebRTC is disabled by privacy policy', 'NotAllowedError');
      }};
      cloakFn(blocked, 'RTCPeerConnection');
      if ('RTCPeerConnection' in window) window.RTCPeerConnection = blocked;
      if ('webkitRTCPeerConnection' in window) window.webkitRTCPeerConnection = blocked;
    }} catch (_) {{}}
  }}
}})();"#,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use veil_core::{FingerprintGenerator, OsType};

    #[test]
    fn stealth_script_contains_seed_and_fingerprint_values() {
        let fp = FingerprintGenerator::generate(777, OsType::Windows, 158);
        let script = build_stealth_script(&fp);
        assert!(script.contains("__veil_applied_seed"));
        assert!(script.contains(&fp.webgl_renderer));
        assert!(script.contains("[native code]"));
    }

    #[test]
    fn different_seeds_yield_distinct_scripts() {
        let a = build_stealth_script(&FingerprintGenerator::generate(1, OsType::Windows, 158));
        let b = build_stealth_script(&FingerprintGenerator::generate(2, OsType::Windows, 158));
        assert_ne!(a, b);
    }
}
