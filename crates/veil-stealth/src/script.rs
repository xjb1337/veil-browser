use veil_core::{
    default_fonts_for, FingerprintConfig, NoiseMode, OsType, StealthMode, WebRtcMode,
};

fn build_effective_fonts(fp: &FingerprintConfig) -> Vec<String> {
    let primary_lang = fp.languages.first().map(|s| s.as_str()).unwrap_or("en-US");
    let is_zh = primary_lang.to_ascii_lowercase().starts_with("zh");

    if fp.fonts.is_empty() {
        return default_fonts_for(fp.os, primary_lang);
    }

    if is_zh {
        return fp.fonts.clone();
    }

    let cjk_markers = [
        "yahei", "simsun", "simhei", "kaiti", "fangsong", "pingfang", "heiti", "songti",
        "hiragino", "meiryo", "yu gothic", "malgun", "noto sans cjk", "source han",
    ];
    let filtered: Vec<String> = fp
        .fonts
        .iter()
        .filter(|f| {
            let low = f.to_ascii_lowercase();
            !cjk_markers.iter().any(|m| low.contains(m))
        })
        .cloned()
        .collect();

    if filtered.is_empty() {
        default_fonts_for(fp.os, primary_lang)
    } else {
        filtered
    }
}

fn build_voice_specs(os: OsType, primary_lang: &str) -> Vec<(&'static str, &'static str, bool)> {
    let low = primary_lang.to_ascii_lowercase();
    if low.starts_with("zh-tw") || low.starts_with("zh-hk") {
        return vec![
            ("Microsoft Hanhan - Chinese (Traditional, Taiwan)", "zh-TW", true),
            ("Microsoft Zhiwei - Chinese (Traditional, Taiwan)", "zh-TW", false),
            ("Microsoft David - English (United States)", "en-US", false),
        ];
    }
    if low.starts_with("zh") {
        return vec![
            ("Microsoft Huihui - Chinese (Simplified, PRC)", "zh-CN", true),
            ("Microsoft Kangkang - Chinese (Simplified, PRC)", "zh-CN", false),
            ("Microsoft Yaoyao - Chinese (Simplified, PRC)", "zh-CN", false),
            ("Microsoft David - English (United States)", "en-US", false),
        ];
    }
    if low.starts_with("ja") {
        return vec![
            ("Microsoft Haruka - Japanese (Japan)", "ja-JP", true),
            ("Microsoft Ayumi - Japanese (Japan)", "ja-JP", false),
            ("Google 日本語", "ja-JP", false),
            ("Microsoft David - English (United States)", "en-US", false),
        ];
    }
    if low.starts_with("ko") {
        return vec![
            ("Microsoft Heami - Korean (Korea)", "ko-KR", true),
            ("Google 한국의", "ko-KR", false),
            ("Microsoft David - English (United States)", "en-US", false),
        ];
    }
    if low.starts_with("de") {
        return vec![
            ("Microsoft Hedda - German (Germany)", "de-DE", true),
            ("Microsoft Katja - German (Germany)", "de-DE", false),
            ("Google Deutsch", "de-DE", false),
        ];
    }
    if low.starts_with("fr") {
        return vec![
            ("Microsoft Hortense - French (France)", "fr-FR", true),
            ("Google français", "fr-FR", false),
        ];
    }
    if low.starts_with("en-gb") {
        return vec![
            ("Microsoft Hazel - English (Great Britain)", "en-GB", true),
            ("Microsoft George - English (Great Britain)", "en-GB", false),
            ("Google UK English Female", "en-GB", false),
            ("Google UK English Male", "en-GB", false),
        ];
    }

    match os {
        OsType::MacOS => vec![
            ("Samantha", "en-US", true),
            ("Alex", "en-US", false),
            ("Victoria", "en-US", false),
            ("Google US English", "en-US", false),
        ],
        OsType::Linux => vec![
            ("Google US English", "en-US", true),
            ("English (America)", "en-US", false),
        ],
        OsType::Windows => vec![
            ("Microsoft David - English (United States)", "en-US", true),
            ("Microsoft Mark - English (United States)", "en-US", false),
            ("Microsoft Zira - English (United States)", "en-US", false),
            ("Google US English", "en-US", false),
        ],
    }
}

fn build_cfg_json(fp: &FingerprintConfig) -> serde_json::Value {
    let primary_lang = fp.languages.first().map(|s| s.as_str()).unwrap_or("en-US");
    let effective_fonts = build_effective_fonts(fp);
    let voices: Vec<serde_json::Value> = build_voice_specs(fp.os, primary_lang)
        .into_iter()
        .map(|(name, lang, is_default)| {
            serde_json::json!({
                "name": name,
                "voiceURI": name,
                "lang": lang,
                "localService": true,
                "default": is_default,
            })
        })
        .collect();

    let os_platform = match fp.os {
        OsType::Windows => "Windows",
        OsType::MacOS => "macOS",
        OsType::Linux => "Linux",
    };

    serde_json::json!({
        "seed": fp.seed,
        "osPlatform": os_platform,
        "userAgent": fp.user_agent,
        "platform": fp.platform,
        "languages": fp.languages,
        "timezone": fp.timezone,
        "screenWidth": fp.screen_width,
        "screenHeight": fp.screen_height,
        "dpr": fp.device_scale_factor,
        "hardwareConcurrency": fp.hardware_concurrency,
        "deviceMemory": fp.device_memory.min(8),
        "webglVendor": fp.webgl_vendor,
        "webglRenderer": fp.webgl_renderer,
        "canvasNoise": fp.canvas_mode == NoiseMode::Noise,
        "audioNoise": fp.audio_mode == NoiseMode::Noise,
        "rectsNoise": fp.client_rects_mode == NoiseMode::Noise,
        "webrtcDisabled": fp.webrtc_mode == WebRtcMode::Disabled,
        "fonts": effective_fonts,
        "voices": voices,
    })
}

/// Build an idempotent stealth script injected at `document_start` in the page MAIN world.
/// In `StealthMode::Native`, returns an empty string so zero JS prototype tampering is performed.
pub fn build_stealth_script(fp: &FingerprintConfig) -> String {
    if fp.stealth_mode == StealthMode::Native {
        return String::new();
    }

    let cfg_json = build_cfg_json(fp);

    format!(
        r#"(() => {{
  const CFG = {cfg_json};
  const GUARD_KEY = Symbol.for('veil.fn.guard');
  try {{
    if (Function.prototype.toString.call(GUARD_KEY) === 'veil-ok') return;
  }} catch (_) {{}}
  const nativeMap = new WeakMap();
  const patchedWindows = new WeakSet();
  const baseOrigToString = Function.prototype.toString;

  function applyNative(target, thisArg, argArray) {{
    try {{
      return Reflect.apply(target, thisArg, argArray);
    }} catch (err) {{
      if (err && typeof err.stack === 'string') {{
        err.stack = err.stack
          .split('\n')
          .filter((line) => !/\b(applyNative|Object\.apply|Reflect\.apply)\b/.test(line))
          .join('\n');
      }}
      throw err;
    }}
  }}

  function patchFunctionToString(win) {{
    if (!win || patchedWindows.has(win)) return;
    let fnProto;
    try {{
      fnProto = win.Function && win.Function.prototype;
    }} catch (_) {{
      return;
    }}
    if (!fnProto || typeof fnProto.toString !== 'function') return;
    patchedWindows.add(win);
    const origToStr = fnProto.toString;
    const proxiedToStr = new Proxy(origToStr, {{
      apply(target, thisArg, argArray) {{
        if (thisArg === GUARD_KEY) return 'veil-ok';
        if (nativeMap.has(thisArg)) {{
          return nativeMap.get(thisArg);
        }}
        return applyNative(target, thisArg, argArray);
      }},
    }});
    try {{
      nativeMap.set(proxiedToStr, origToStr.call(origToStr));
      Object.defineProperty(fnProto, 'toString', {{
        value: proxiedToStr,
        writable: true,
        enumerable: false,
        configurable: true,
      }});
    }} catch (_) {{}}
  }}

  patchFunctionToString(window);

  function proxyMethod(obj, prop, applyHandler) {{
    if (!obj) return null;
    const desc = Object.getOwnPropertyDescriptor(obj, prop);
    if (!desc || typeof desc.value !== 'function' || !desc.configurable) return null;
    const orig = desc.value;
    const proxy = new Proxy(orig, {{ apply: applyHandler }});
    nativeMap.set(proxy, baseOrigToString.call(orig));
    try {{
      Object.defineProperty(obj, prop, {{
        value: proxy,
        writable: desc.writable,
        enumerable: desc.enumerable,
        configurable: desc.configurable,
      }});
      return orig;
    }} catch (_) {{
      return null;
    }}
  }}

  function proxyGetter(proto, prop, getHandler) {{
    if (!proto) return null;
    const desc = Object.getOwnPropertyDescriptor(proto, prop);
    if (!desc || typeof desc.get !== 'function' || !desc.configurable) return null;
    const origGet = desc.get;
    const proxy = new Proxy(origGet, {{ apply: getHandler }});
    nativeMap.set(proxy, baseOrigToString.call(origGet));
    try {{
      Object.defineProperty(proto, prop, {{
        get: proxy,
        set: desc.set,
        enumerable: desc.enumerable,
        configurable: desc.configurable,
      }});
      return origGet;
    }} catch (_) {{
      return null;
    }}
  }}

  // Protect same-origin iframe probes against Function.prototype.toString cross-realm checks
  try {{
    if (typeof HTMLIFrameElement !== 'undefined' && HTMLIFrameElement.prototype) {{
      proxyGetter(HTMLIFrameElement.prototype, 'contentWindow', (target, thisArg, argArray) => {{
        const w = applyNative(target, thisArg, argArray);
        try {{
          if (w) patchFunctionToString(w);
        }} catch (_) {{}}
        return w;
      }});
      proxyGetter(HTMLIFrameElement.prototype, 'contentDocument', (target, thisArg, argArray) => {{
        const doc = applyNative(target, thisArg, argArray);
        try {{
          if (doc && doc.defaultView) patchFunctionToString(doc.defaultView);
        }} catch (_) {{}}
        return doc;
      }});
    }}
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
  function mix32(x) {{
    x = (x ^ (x >>> 16)) >>> 0;
    x = Math.imul(x, 0x85ebca6b) >>> 0;
    x = (x ^ (x >>> 13)) >>> 0;
    x = Math.imul(x, 0xc2b2ae35) >>> 0;
    return (x ^ (x >>> 16)) >>> 0;
  }}
  const seedLow = Number(BigInt(CFG.seed) & 0xffffffffn) >>> 0;
  const seedHigh = Number((BigInt(CFG.seed) >> 32n) & 0xffffffffn) >>> 0;
  const baseSeed = (seedLow ^ seedHigh) >>> 0;

  // 1. Conditional navigator overrides (only patch when native disagrees with CFG; webdriver & userAgentData left native)
  try {{
    const navProto = Object.getPrototypeOf(navigator);
    if (CFG.platform && navigator.platform !== CFG.platform) {{
      proxyGetter(navProto, 'platform', () => CFG.platform);
    }}
    if (typeof CFG.hardwareConcurrency === 'number' && navigator.hardwareConcurrency !== CFG.hardwareConcurrency) {{
      const hc = CFG.hardwareConcurrency;
      proxyGetter(navProto, 'hardwareConcurrency', () => hc);
    }}
    const targetDevMem = Math.min(8, Number(CFG.deviceMemory) || 8);
    if ('deviceMemory' in navigator && navigator.deviceMemory !== targetDevMem) {{
      proxyGetter(navProto, 'deviceMemory', () => targetDevMem);
    }}
    if (Array.isArray(CFG.languages) && CFG.languages.length > 0) {{
      const langs = Object.freeze([...CFG.languages]);
      if (navigator.language !== langs[0]) {{
        proxyGetter(navProto, 'language', () => langs[0]);
      }}
      if (JSON.stringify(navigator.languages) !== JSON.stringify(langs)) {{
        proxyGetter(navProto, 'languages', () => langs);
      }}
    }}
  }} catch (_) {{}}

  // 2. Conditional Screen & DPR overrides
  try {{
    const scrProto = Object.getPrototypeOf(screen);
    if (screen.width !== CFG.screenWidth) {{
      proxyGetter(scrProto, 'width', () => CFG.screenWidth);
    }}
    if (screen.height !== CFG.screenHeight) {{
      proxyGetter(scrProto, 'height', () => CFG.screenHeight);
    }}
    if (screen.availWidth !== CFG.screenWidth) {{
      proxyGetter(scrProto, 'availWidth', () => CFG.screenWidth);
    }}
    const targetAvailH = Math.max(400, CFG.screenHeight - 40);
    if (screen.availHeight !== targetAvailH) {{
      proxyGetter(scrProto, 'availHeight', () => targetAvailH);
    }}
    if (screen.colorDepth !== 24) {{
      proxyGetter(scrProto, 'colorDepth', () => 24);
    }}
    if (screen.pixelDepth !== 24) {{
      proxyGetter(scrProto, 'pixelDepth', () => 24);
    }}
    if (window.devicePixelRatio !== CFG.dpr) {{
      proxyGetter(window, 'devicePixelRatio', () => CFG.dpr);
    }}
  }} catch (_) {{}}

  // 3. WebGL vendor / renderer override (preserving native receiver brand check & sanitized stack)
  function patchWebGL(ctor) {{
    if (!ctor || !ctor.prototype) return;
    proxyMethod(ctor.prototype, 'getParameter', (target, thisArg, argArray) => {{
      const res = applyNative(target, thisArg, argArray);
      const param = argArray[0];
      if (param === 37445) return CFG.webglVendor;
      if (param === 37446) return CFG.webglRenderer;
      return res;
    }});
  }}
  if (typeof WebGLRenderingContext !== 'undefined') patchWebGL(WebGLRenderingContext);
  if (typeof WebGL2RenderingContext !== 'undefined') patchWebGL(WebGL2RenderingContext);

  // 4. SpeechSynthesis voices spoofing (prefers filtered native SpeechSynthesisVoice instances)
  try {{
    if (typeof window.speechSynthesis !== 'undefined' && Array.isArray(CFG.voices)) {{
      const primaryLang = (Array.isArray(CFG.languages) && CFG.languages[0]) ? String(CFG.languages[0]).toLowerCase() : 'en-us';
      const langPrefix = primaryLang.split('-')[0];
      const fallbackVoices = Object.freeze(
        CFG.voices.map((v) => {{
          const obj = typeof SpeechSynthesisVoice !== 'undefined'
            ? Object.create(SpeechSynthesisVoice.prototype)
            : {{}};
          Object.defineProperties(obj, {{
            voiceURI: {{ value: v.voiceURI, enumerable: true, configurable: false, writable: false }},
            name: {{ value: v.name, enumerable: true, configurable: false, writable: false }},
            lang: {{ value: v.lang, enumerable: true, configurable: false, writable: false }},
            localService: {{ value: !!v.localService, enumerable: true, configurable: false, writable: false }},
            default: {{ value: !!v.default, enumerable: true, configurable: false, writable: false }},
          }});
          return Object.freeze(obj);
        }})
      );
      const ssProto = Object.getPrototypeOf(window.speechSynthesis);
      const targetHost = (ssProto && Object.getOwnPropertyDescriptor(ssProto, 'getVoices'))
        ? ssProto
        : window.speechSynthesis;
      proxyMethod(targetHost, 'getVoices', (target, thisArg, argArray) => {{
        const realVoices = applyNative(target, thisArg, argArray);
        if (Array.isArray(realVoices) && realVoices.length > 0) {{
          const filtered = realVoices.filter((v) => {{
            const vLang = String((v && v.lang) || '').toLowerCase();
            if (!vLang.startsWith(langPrefix)) return false;
            if (CFG.osPlatform !== 'Windows' && String((v && v.name) || '').includes('Microsoft')) return false;
            return true;
          }});
          if (filtered.length > 0) return Object.freeze(filtered);
        }}
        return fallbackVoices;
      }});
    }}
  }} catch (_) {{}}

  // 5. Smart whitelist font guard (queryLocalFonts, document.fonts, measureText, DOM probe)
  try {{
    const GENERIC_FAMILIES = new Set([
      'serif', 'sans-serif', 'monospace', 'cursive', 'fantasy', 'system-ui',
      'ui-sans-serif', 'ui-serif', 'ui-monospace', 'ui-rounded', 'emoji', 'math', 'fangsong',
    ]);
    const ALLOWED_FONTS = new Set(
      (Array.isArray(CFG.fonts) ? CFG.fonts : []).map((f) => String(f).trim().toLowerCase())
    );

    function cleanFamilyName(raw) {{
      return String(raw || '').trim().replace(/^['"]+|['"]+$/g, '');
    }}

    function analyzeFontList(familyListStr) {{
      const parts = String(familyListStr || '').split(',').map((s) => s.trim()).filter(Boolean);
      const kept = [];
      let strippedNonGeneric = false;
      let hasGeneric = false;
      for (const raw of parts) {{
        const clean = cleanFamilyName(raw).toLowerCase();
        if (!clean) continue;
        if (GENERIC_FAMILIES.has(clean)) {{
          hasGeneric = true;
          kept.push(raw);
        }} else if (ALLOWED_FONTS.has(clean)) {{
          kept.push(raw);
        }} else {{
          strippedNonGeneric = true;
        }}
      }}
      return {{ kept, strippedNonGeneric, hasGeneric }};
    }}

    if (typeof window.queryLocalFonts === 'function') {{
      proxyMethod(window, 'queryLocalFonts', async () => []);
    }}

    if (typeof FontFaceSet !== 'undefined' && FontFaceSet.prototype) {{
      proxyMethod(FontFaceSet.prototype, 'check', (target, thisArg, argArray) => {{
        try {{
          const fontSpec = argArray[0];
          const m = String(fontSpec || '').match(/^\s*(?:[\w-]+\s+)*\d+(?:\.\d+)?(?:px|pt|em|rem|%)(?:\/[\d.]+)?\s+(.+)$/i);
          if (m && m[1]) {{
            const info = analyzeFontList(m[1]);
            if (info.strippedNonGeneric && info.kept.filter((x) => !GENERIC_FAMILIES.has(cleanFamilyName(x).toLowerCase())).length === 0) {{
              return false;
            }}
          }}
        }} catch (_) {{}}
        return applyNative(target, thisArg, argArray);
      }});
    }}

    if (typeof CanvasRenderingContext2D !== 'undefined' && CanvasRenderingContext2D.prototype) {{
      proxyMethod(CanvasRenderingContext2D.prototype, 'measureText', (target, thisArg, argArray) => {{
        const origFont = thisArg && thisArg.font;
        try {{
          const m = String(origFont || '').match(/^(.*?\b\d+(?:\.\d+)?(?:px|pt|em|rem|%)(?:\s*\/\s*[\d.]+(?:px|pt|em|rem|%)?)?\s+)(.+)$/i);
          if (m && m[2]) {{
            const info = analyzeFontList(m[2]);
            if (info.strippedNonGeneric) {{
              const fallback = info.kept.length > 0 ? info.kept.join(', ') : 'sans-serif';
              thisArg.font = m[1] + fallback;
              try {{
                return applyNative(target, thisArg, argArray);
              }} finally {{
                thisArg.font = origFont;
              }}
            }}
          }}
        }} catch (_) {{}}
        return applyNative(target, thisArg, argArray);
      }});
    }}

    function withFilteredInlineFont(el, fn) {{
      if (el && el.style && el.style.fontFamily) {{
        const rawFamily = el.style.fontFamily;
        if (rawFamily.includes(',')) {{
          const info = analyzeFontList(rawFamily);
          if (info.strippedNonGeneric && info.hasGeneric) {{
            el.style.fontFamily = info.kept.join(', ');
            try {{
              return fn();
            }} finally {{
              el.style.fontFamily = rawFamily;
            }}
          }}
        }}
      }}
      return fn();
    }}

    if (typeof HTMLElement !== 'undefined' && HTMLElement.prototype) {{
      proxyGetter(HTMLElement.prototype, 'offsetWidth', (target, thisArg, argArray) => {{
        return withFilteredInlineFont(thisArg, () => applyNative(target, thisArg, argArray));
      }});
      proxyGetter(HTMLElement.prototype, 'offsetHeight', (target, thisArg, argArray) => {{
        return withFilteredInlineFont(thisArg, () => applyNative(target, thisArg, argArray));
      }});
    }}
  }} catch (_) {{}}

  // 6. Intl.DateTimeFormat timezone fallback (only applies when native differs from CFG.timezone)
  try {{
    if (CFG.timezone && typeof Intl !== 'undefined' && typeof Intl.DateTimeFormat === 'function') {{
      const nativeTz = new Intl.DateTimeFormat().resolvedOptions().timeZone;
      if (nativeTz !== CFG.timezone) {{
        const OrigDTF = Intl.DateTimeFormat;
        const primaryLocale = Array.isArray(CFG.languages) && CFG.languages[0] ? CFG.languages[0] : undefined;
        const patchArgs = (argArray) => {{
          const locales = argArray[0] === undefined ? primaryLocale : argArray[0];
          const opts = argArray[1] ? Object.assign({{}}, argArray[1]) : {{}};
          if (!opts.timeZone) opts.timeZone = CFG.timezone;
          return [locales, opts];
        }};
        const proxiedDTF = new Proxy(OrigDTF, {{
          apply(target, thisArg, argArray) {{
            return applyNative(target, thisArg, patchArgs(argArray));
          }},
          construct(target, argArray, newTarget) {{
            return Reflect.construct(target, patchArgs(argArray), newTarget);
          }},
        }});
        nativeMap.set(proxiedDTF, baseOrigToString.call(OrigDTF));
        Intl.DateTimeFormat = proxiedDTF;
      }}
    }}
  }} catch (_) {{}}

  // 7. Detector-safe & redraw-idempotent Canvas 2D noise on readback
  if (CFG.canvasNoise && typeof HTMLCanvasElement !== 'undefined' && typeof CanvasRenderingContext2D !== 'undefined') {{
    const skipNoiseCanvases = new WeakSet();
    const emittedDataUrls = new Set();

    function rememberDataUrl(url) {{
      if (typeof url !== 'string' || !url.startsWith('data:')) return;
      if (emittedDataUrls.size >= 64) {{
        const oldest = emittedDataUrls.values().next().value;
        if (oldest !== undefined) emittedDataUrls.delete(oldest);
      }}
      emittedDataUrls.add(url);
    }}

    const origPutImageData = proxyMethod(
      CanvasRenderingContext2D.prototype,
      'putImageData',
      (target, thisArg, argArray) => {{
        if (thisArg && thisArg.canvas) {{
          skipNoiseCanvases.add(thisArg.canvas);
        }}
        return applyNative(target, thisArg, argArray);
      }}
    );

    proxyMethod(
      CanvasRenderingContext2D.prototype,
      'drawImage',
      (target, thisArg, argArray) => {{
        try {{
          const src = argArray[0];
          if (thisArg && thisArg.canvas && src) {{
            if (typeof HTMLCanvasElement !== 'undefined' && src instanceof HTMLCanvasElement) {{
              if (skipNoiseCanvases.has(src)) {{
                skipNoiseCanvases.add(thisArg.canvas);
              }}
            }} else if (typeof HTMLImageElement !== 'undefined' && src instanceof HTMLImageElement) {{
              const srcUrl = src.currentSrc || src.src || '';
              if (emittedDataUrls.has(srcUrl)) {{
                skipNoiseCanvases.add(thisArg.canvas);
              }}
            }}
          }}
        }} catch (_) {{}}
        return applyNative(target, thisArg, argArray);
      }}
    );

    function hasRichContent(data, width, height) {{
      if (width < 32 || height < 16) return false;
      const totalPixels = width * height;
      const sampleCount = Math.min(512, totalPixels);
      const step = Math.max(1, Math.floor(totalPixels / sampleCount));
      const distinct = new Set();
      for (let p = 0; p < totalPixels; p += step) {{
        const idx = p * 4;
        if (data[idx + 3] > 0) {{
          distinct.add((data[idx] << 16) | (data[idx + 1] << 8) | data[idx + 2]);
          if (distinct.size >= 16) return true;
        }}
      }}
      return distinct.size >= 16;
    }}

    function applySafePixelJitter(data, width, height, offsetX, offsetY) {{
      if (!hasRichContent(data, width, height)) return;
      for (let y = 0; y < height; y++) {{
        for (let x = 0; x < width - 1; x++) {{
          const idx = (y * width + x) * 4;
          if (data[idx + 3] === 0) continue;
          const nIdx = idx + 4;
          if (
            data[idx] === data[nIdx] &&
            data[idx + 1] === data[nIdx + 1] &&
            data[idx + 2] === data[nIdx + 2]
          ) {{
            continue;
          }}
          const h = mix32(
            baseSeed ^
            Math.imul((offsetX + x) | 0, 374761393) ^
            Math.imul((offsetY + y) | 0, 668265263)
          );
          if ((h & 0x3ff) === 0) {{
            const channel = (h >>> 11) % 3;
            const pIdx = idx + channel;
            const cur = data[pIdx];
            const delta = ((h >>> 10) & 1) === 0 ? 1 : -1;
            let next = cur + delta;
            if (next > 255) next = cur - 1;
            else if (next < 0) next = cur + 1;
            data[pIdx] = next;
          }}
        }}
      }}
    }}

    const origGetImageData = proxyMethod(
      CanvasRenderingContext2D.prototype,
      'getImageData',
      (target, thisArg, argArray) => {{
        const img = applyNative(target, thisArg, argArray);
        try {{
          if (thisArg && thisArg.canvas && !skipNoiseCanvases.has(thisArg.canvas)) {{
            const ox = Math.trunc(Number(argArray[0]) || 0);
            const oy = Math.trunc(Number(argArray[1]) || 0);
            applySafePixelJitter(img.data, img.width, img.height, ox, oy);
          }}
        }} catch (_) {{}}
        return img;
      }}
    );

    function cloneNoisyCanvas(src) {{
      if (!origGetImageData || !origPutImageData) return null;
      if (!src || src.width < 32 || src.height < 16 || skipNoiseCanvases.has(src)) return null;
      const ctx2d = src.getContext('2d');
      if (!ctx2d) return null;
      const copy = document.createElement('canvas');
      copy.width = src.width;
      copy.height = src.height;
      const copyCtx = copy.getContext('2d');
      if (!copyCtx) return null;
      copyCtx.drawImage(src, 0, 0);
      const img = origGetImageData.call(copyCtx, 0, 0, copy.width, copy.height);
      if (!hasRichContent(img.data, copy.width, copy.height)) return null;
      applySafePixelJitter(img.data, copy.width, copy.height, 0, 0);
      origPutImageData.call(copyCtx, img, 0, 0);
      return copy;
    }}

    proxyMethod(HTMLCanvasElement.prototype, 'toDataURL', (target, thisArg, argArray) => {{
      const copy = (() => {{
        try {{
          return cloneNoisyCanvas(thisArg);
        }} catch (_) {{
          return null;
        }}
      }})();
      if (copy) {{
        const out = applyNative(target, copy, argArray);
        rememberDataUrl(out);
        return out;
      }}
      return applyNative(target, thisArg, argArray);
    }});

    proxyMethod(HTMLCanvasElement.prototype, 'toBlob', (target, thisArg, argArray) => {{
      const copy = (() => {{
        try {{
          return cloneNoisyCanvas(thisArg);
        }} catch (_) {{
          return null;
        }}
      }})();
      if (copy) return applyNative(target, copy, argArray);
      return applyNative(target, thisArg, argArray);
    }});
  }}

  // 8. Detector-safe & cross-API consistent AudioContext noise (skips silence, ConstantSourceNode, copyToChannel)
  if (CFG.audioNoise && typeof AudioBuffer !== 'undefined' && AudioBuffer.prototype) {{
    const processedChannels = new WeakSet();
    const skipAudioBuffers = new WeakSet();
    let origGetChannelData = null;

    function applyAudioJitter(audioBuf, buf, channelIdx) {{
      if (!buf || processedChannels.has(buf) || skipAudioBuffers.has(audioBuf)) return buf;
      processedChannels.add(buf);
      if (buf.length < 128) return buf;
      let minVal = Infinity;
      let maxVal = -Infinity;
      for (let i = 0; i < buf.length; i++) {{
        const v = buf[i];
        if (v < minVal) minVal = v;
        if (v > maxVal) maxVal = v;
      }}
      if (!Number.isFinite(minVal) || (maxVal - minVal) < 1e-6) return buf;
      const ch = Math.trunc(Number(channelIdx) || 0);
      const prng = mulberry32((baseSeed ^ Math.imul(audioBuf.length, 2654435761) ^ (ch + 1)) >>> 0);
      const stride = Math.max(1, Math.floor(buf.length / 32));
      for (let i = 0; i < buf.length; i += stride) {{
        if (Math.abs(buf[i]) > 1e-6) {{
          buf[i] = buf[i] + (prng() - 0.5) * 1e-7;
        }}
      }}
      return buf;
    }}

    proxyMethod(
      AudioBuffer.prototype,
      'copyToChannel',
      (target, thisArg, argArray) => {{
        if (thisArg) {{
          skipAudioBuffers.add(thisArg);
        }}
        return applyNative(target, thisArg, argArray);
      }}
    );

    origGetChannelData = proxyMethod(
      AudioBuffer.prototype,
      'getChannelData',
      (target, thisArg, argArray) => {{
        const buf = applyNative(target, thisArg, argArray);
        try {{
          return applyAudioJitter(thisArg, buf, argArray[0]);
        }} catch (_) {{
          return buf;
        }}
      }}
    );

    proxyMethod(
      AudioBuffer.prototype,
      'copyFromChannel',
      (target, thisArg, argArray) => {{
        try {{
          if (origGetChannelData && argArray.length >= 2) {{
            const backing = origGetChannelData.call(thisArg, argArray[1]);
            applyAudioJitter(thisArg, backing, argArray[1]);
          }}
        }} catch (_) {{}}
        return applyNative(target, thisArg, argArray);
      }}
    );
  }}

  // 9. Consistent ClientRects sub-pixel jitter (getBoundingClientRect + getClientRects)
  if (CFG.rectsNoise && typeof Element !== 'undefined' && Element.prototype) {{
    const rectPrng = mulberry32((baseSeed ^ 0x9e3779b9) >>> 0);
    const jitter = (rectPrng() - 0.5) * 0.0002;

    proxyMethod(Element.prototype, 'getBoundingClientRect', (target, thisArg, argArray) => {{
      const r = applyNative(target, thisArg, argArray);
      if (typeof DOMRect !== 'undefined') {{
        return new DOMRect(r.x + jitter, r.y + jitter, r.width, r.height);
      }}
      return r;
    }});

    proxyMethod(Element.prototype, 'getClientRects', (target, thisArg, argArray) => {{
      const list = applyNative(target, thisArg, argArray);
      if (!list || typeof DOMRect === 'undefined') return list;
      const shifted = [];
      for (let i = 0; i < list.length; i++) {{
        const r = list[i];
        shifted.push(new DOMRect(r.x + jitter, r.y + jitter, r.width, r.height));
      }}
      const origItem = list.item;
      const itemProxy = typeof origItem === 'function'
        ? new Proxy(origItem, {{
            apply(t, _this, args) {{
              const idx = Number(args[0]);
              if (Number.isInteger(idx) && idx >= 0 && idx < shifted.length) {{
                return shifted[idx];
              }}
              return null;
            }},
          }})
        : undefined;
      if (itemProxy && typeof origItem === 'function') {{
        nativeMap.set(itemProxy, baseOrigToString.call(origItem));
      }}
      const iterFn = function* () {{
        for (let i = 0; i < shifted.length; i++) yield shifted[i];
      }};
      return new Proxy(list, {{
        get(t, prop) {{
          if (prop === 'length') return shifted.length;
          if (prop === 'item' && itemProxy) return itemProxy;
          if (prop === Symbol.iterator) return iterFn;
          if (typeof prop === 'string' && /^(?:0|[1-9]\d*)$/.test(prop)) {{
            const idx = Number(prop);
            if (idx < shifted.length) return shifted[idx];
          }}
          const val = Reflect.get(t, prop, t);
          return typeof val === 'function' ? val.bind(t) : val;
        }},
      }});
    }});
  }}
}})();"#,
    )
}

/// Build a lightweight stealth script for Web Workers (`worker`, `shared_worker`, `service_worker`).
/// In `StealthMode::Native`, only syncs `WorkerNavigator.prototype.platform` when cross-OS mismatch exists
/// (otherwise exits immediately touching zero prototypes).
pub fn build_worker_stealth_script(fp: &FingerprintConfig) -> String {
    if fp.stealth_mode == StealthMode::Native {
        let platform_json = serde_json::json!(fp.platform);
        return format!(
            r#"(() => {{
  const TARGET_PLATFORM = {platform_json};
  const nav = self.navigator;
  if (!nav || !TARGET_PLATFORM || nav.platform === TARGET_PLATFORM) return;
  const navProto = Object.getPrototypeOf(nav);
  if (!navProto) return;
  const desc = Object.getOwnPropertyDescriptor(navProto, 'platform');
  if (!desc || typeof desc.get !== 'function' || !desc.configurable) return;

  const GUARD_KEY = Symbol.for('veil.fn.guard');
  try {{
    if (Function.prototype.toString.call(GUARD_KEY) === 'veil-ok') return;
  }} catch (_) {{}}

  const nativeMap = new WeakMap();
  const baseOrigToString = Function.prototype.toString;
  const origGet = desc.get;
  const proxiedGet = new Proxy(origGet, {{ apply: () => TARGET_PLATFORM }});
  nativeMap.set(proxiedGet, baseOrigToString.call(origGet));

  try {{
    const fnProto = self.Function && self.Function.prototype;
    if (fnProto && typeof fnProto.toString === 'function') {{
      const origToStr = fnProto.toString;
      const proxiedToStr = new Proxy(origToStr, {{
        apply(target, thisArg, argArray) {{
          if (thisArg === GUARD_KEY) return 'veil-ok';
          if (nativeMap.has(thisArg)) return nativeMap.get(thisArg);
          try {{
            return Reflect.apply(target, thisArg, argArray);
          }} catch (err) {{
            if (err && typeof err.stack === 'string') {{
              err.stack = err.stack
                .split('\n')
                .filter((line) => !/\b(Object\.apply|Reflect\.apply)\b/.test(line))
                .join('\n');
            }}
            throw err;
          }}
        }},
      }});
      nativeMap.set(proxiedToStr, origToStr.call(origToStr));
      Object.defineProperty(fnProto, 'toString', {{
        value: proxiedToStr,
        writable: true,
        enumerable: false,
        configurable: true,
      }});
    }}
    Object.defineProperty(navProto, 'platform', {{
      get: proxiedGet,
      set: desc.set,
      enumerable: desc.enumerable,
      configurable: desc.configurable,
    }});
  }} catch (_) {{}}
}})();"#,
        );
    }

    let cfg_json = build_cfg_json(fp);

    format!(
        r#"(() => {{
  const CFG = {cfg_json};
  const GUARD_KEY = Symbol.for('veil.fn.guard');
  try {{
    if (Function.prototype.toString.call(GUARD_KEY) === 'veil-ok') return;
  }} catch (_) {{}}
  const nativeMap = new WeakMap();
  const baseOrigToString = Function.prototype.toString;

  function applyNative(target, thisArg, argArray) {{
    try {{
      return Reflect.apply(target, thisArg, argArray);
    }} catch (err) {{
      if (err && typeof err.stack === 'string') {{
        err.stack = err.stack
          .split('\n')
          .filter((line) => !/\b(applyNative|Object\.apply|Reflect\.apply)\b/.test(line))
          .join('\n');
      }}
      throw err;
    }}
  }}

  try {{
    const fnProto = self.Function && self.Function.prototype;
    if (fnProto && typeof fnProto.toString === 'function') {{
      const origToStr = fnProto.toString;
      const proxiedToStr = new Proxy(origToStr, {{
        apply(target, thisArg, argArray) {{
          if (thisArg === GUARD_KEY) return 'veil-ok';
          if (nativeMap.has(thisArg)) return nativeMap.get(thisArg);
          return applyNative(target, thisArg, argArray);
        }},
      }});
      nativeMap.set(proxiedToStr, origToStr.call(origToStr));
      Object.defineProperty(fnProto, 'toString', {{
        value: proxiedToStr,
        writable: true,
        enumerable: false,
        configurable: true,
      }});
    }}
  }} catch (_) {{}}

  function proxyGetter(proto, prop, getHandler) {{
    if (!proto) return;
    const desc = Object.getOwnPropertyDescriptor(proto, prop);
    if (!desc || typeof desc.get !== 'function' || !desc.configurable) return;
    const origGet = desc.get;
    const proxy = new Proxy(origGet, {{ apply: getHandler }});
    nativeMap.set(proxy, baseOrigToString.call(origGet));
    try {{
      Object.defineProperty(proto, prop, {{
        get: proxy,
        set: desc.set,
        enumerable: desc.enumerable,
        configurable: desc.configurable,
      }});
    }} catch (_) {{}}
  }}

  function proxyMethod(obj, prop, applyHandler) {{
    if (!obj) return;
    const desc = Object.getOwnPropertyDescriptor(obj, prop);
    if (!desc || typeof desc.value !== 'function' || !desc.configurable) return;
    const orig = desc.value;
    const proxy = new Proxy(orig, {{ apply: applyHandler }});
    nativeMap.set(proxy, baseOrigToString.call(orig));
    try {{
      Object.defineProperty(obj, prop, {{
        value: proxy,
        writable: desc.writable,
        enumerable: desc.enumerable,
        configurable: desc.configurable,
      }});
    }} catch (_) {{}}
  }}

  try {{
    const nav = self.navigator;
    if (nav) {{
      const navProto = Object.getPrototypeOf(nav);
      if (CFG.userAgent && nav.userAgent !== CFG.userAgent) {{
        proxyGetter(navProto, 'userAgent', () => CFG.userAgent);
      }}
      if (CFG.platform && nav.platform !== CFG.platform) {{
        proxyGetter(navProto, 'platform', () => CFG.platform);
      }}
      if (typeof CFG.hardwareConcurrency === 'number' && nav.hardwareConcurrency !== CFG.hardwareConcurrency) {{
        const hc = CFG.hardwareConcurrency;
        proxyGetter(navProto, 'hardwareConcurrency', () => hc);
      }}
      const targetDevMem = Math.min(8, Number(CFG.deviceMemory) || 8);
      if ('deviceMemory' in nav && nav.deviceMemory !== targetDevMem) {{
        proxyGetter(navProto, 'deviceMemory', () => targetDevMem);
      }}
      if (Array.isArray(CFG.languages) && CFG.languages.length > 0) {{
        const langs = Object.freeze([...CFG.languages]);
        if (nav.language !== langs[0]) {{
          proxyGetter(navProto, 'language', () => langs[0]);
        }}
        if (JSON.stringify(nav.languages) !== JSON.stringify(langs)) {{
          proxyGetter(navProto, 'languages', () => langs);
        }}
      }}
    }}
  }} catch (_) {{}}

  function patchWebGL(ctor) {{
    if (!ctor || !ctor.prototype) return;
    proxyMethod(ctor.prototype, 'getParameter', (target, thisArg, argArray) => {{
      const res = applyNative(target, thisArg, argArray);
      const param = argArray[0];
      if (param === 37445) return CFG.webglVendor;
      if (param === 37446) return CFG.webglRenderer;
      return res;
    }});
  }}
  if (typeof WebGLRenderingContext !== 'undefined') patchWebGL(WebGLRenderingContext);
  if (typeof WebGL2RenderingContext !== 'undefined') patchWebGL(WebGL2RenderingContext);
}})();"#,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use veil_core::{FingerprintGenerator, OsType, StealthMode};

    #[test]
    fn native_mode_keeps_page_empty_and_worker_minimal_platform_only() {
        let fp = FingerprintGenerator::generate(777, OsType::Windows, 158);
        assert_eq!(fp.stealth_mode, StealthMode::Native);
        assert!(build_stealth_script(&fp).is_empty());
        let worker_script = build_worker_stealth_script(&fp);
        assert!(worker_script.contains("platform"));
        assert!(!worker_script.contains("WebGLRenderingContext"));
        assert!(!worker_script.contains("deviceMemory"));
    }

    #[test]
    fn spoofed_mode_contains_hardened_stealth_hooks() {
        let mut fp = FingerprintGenerator::generate(777, OsType::Windows, 158);
        fp.stealth_mode = StealthMode::Spoofed;
        let script = build_stealth_script(&fp);
        assert!(!script.contains("__veil_applied_seed"));
        assert!(!script.contains("fullVersionList"));
        assert!(!script.contains("'webdriver'"));
        assert!(!script.contains("RTCPeerConnection"));
        assert!(script.contains(&fp.webgl_renderer));
        assert!(script.contains("Microsoft David"));
        assert!(script.contains("hasRichContent"));
        assert!(script.contains("copyFromChannel"));
        assert!(script.contains("copyToChannel"));
        assert!(script.contains("drawImage"));
        assert!(script.contains("applyNative"));
        assert!(script.contains("getClientRects"));
        assert!(script.contains("HTMLIFrameElement"));
    }

    #[test]
    fn spoofed_worker_script_syncs_navigator_and_webgl() {
        let mut fp = FingerprintGenerator::generate(777, OsType::Windows, 158);
        fp.stealth_mode = StealthMode::Spoofed;
        let script = build_worker_stealth_script(&fp);
        assert!(script.contains("deviceMemory"));
        assert!(script.contains("hardwareConcurrency"));
        assert!(script.contains("applyNative"));
        assert!(script.contains(&fp.webgl_renderer));
        assert!(!script.contains("HTMLIFrameElement"));
    }

    #[test]
    fn different_seeds_yield_distinct_spoofed_scripts() {
        let mut fp_a = FingerprintGenerator::generate(1, OsType::Windows, 158);
        fp_a.stealth_mode = StealthMode::Spoofed;
        let mut fp_b = FingerprintGenerator::generate(2, OsType::Windows, 158);
        fp_b.stealth_mode = StealthMode::Spoofed;
        let a = build_stealth_script(&fp_a);
        let b = build_stealth_script(&fp_b);
        assert_ne!(a, b);
    }

    #[test]
    fn non_zh_profile_strips_legacy_cjk_fonts() {
        let mut fp = FingerprintGenerator::generate(123, OsType::Windows, 158);
        fp.fonts.push("Microsoft YaHei".to_string());
        let filtered = build_effective_fonts(&fp);
        assert!(!filtered.iter().any(|f| f == "Microsoft YaHei"));
    }
}
