import { ChevronDown, Search } from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState } from "react";

interface TimezoneComboboxProps {
  value: string;
  onChange: (tz: string) => void;
}

interface TimezoneOption {
  id: string;
  alias: string;
  offset: string;
  searchKey: string;
}

const TZ_ALIASES: Record<string, string> = {
  "America/New_York": "纽约 美东 美国 New York EST",
  "America/Chicago": "芝加哥 美中 美国 Chicago CST",
  "America/Denver": "丹佛 美国山区 Denver MST",
  "America/Los_Angeles": "洛杉矶 美西 旧金山 硅谷 Los Angeles PST",
  "America/Anchorage": "安克雷奇 阿拉斯加 Alaska",
  "Pacific/Honolulu": "檀香山 夏威夷 Hawaii",
  "America/Toronto": "多伦多 加拿大 Toronto",
  "America/Vancouver": "温哥华 加拿大 Vancouver",
  "America/Mexico_City": "墨西哥城 Mexico",
  "America/Sao_Paulo": "圣保罗 巴西 Brazil",
  "America/Argentina/Buenos_Aires": "布宜诺斯艾利斯 阿根廷 Argentina",
  "Europe/London": "伦敦 英国 London UK",
  "Europe/Dublin": "都柏林 爱尔兰 Ireland",
  "Europe/Paris": "巴黎 法国 France",
  "Europe/Berlin": "柏林 德国 Germany",
  "Europe/Amsterdam": "阿姆斯特丹 荷兰 Netherlands",
  "Europe/Zurich": "苏黎世 瑞士 Switzerland",
  "Europe/Madrid": "马德里 西班牙 Spain",
  "Europe/Rome": "罗马 意大利 Italy",
  "Europe/Warsaw": "华沙 波兰 Poland",
  "Europe/Stockholm": "斯德哥尔摩 瑞典 Sweden",
  "Europe/Athens": "雅典 希腊 Greece",
  "Europe/Istanbul": "伊斯坦布尔 土耳其 Turkey",
  "Europe/Moscow": "莫斯科 俄罗斯 Moscow Russia",
  "Europe/Kyiv": "基辅 乌克兰 Ukraine",
  "Asia/Shanghai": "上海 北京 中国 China Beijing",
  "Asia/Hong_Kong": "香港 Hong Kong",
  "Asia/Taipei": "台北 台湾 Taiwan",
  "Asia/Tokyo": "东京 日本 Tokyo Japan",
  "Asia/Seoul": "首尔 韩国 Seoul Korea",
  "Asia/Singapore": "新加坡 Singapore",
  "Asia/Bangkok": "曼谷 泰国 Bangkok Thailand",
  "Asia/Ho_Chi_Minh": "胡志明 越南 Vietnam",
  "Asia/Jakarta": "雅加达 印尼 Indonesia",
  "Asia/Manila": "马尼拉 菲律宾 Philippines",
  "Asia/Kuala_Lumpur": "吉隆坡 马来西亚 Malaysia",
  "Asia/Kolkata": "加尔各答 孟买 印度 India",
  "Asia/Dubai": "迪拜 阿联酋 Dubai UAE",
  "Asia/Riyadh": "利雅得 沙特 Saudi",
  "Asia/Jerusalem": "耶路撒冷 以色列 Israel",
  "Australia/Sydney": "悉尼 澳大利亚 Sydney Australia",
  "Australia/Melbourne": "墨尔本 澳大利亚 Melbourne",
  "Pacific/Auckland": "奥克兰 新西兰 Auckland",
  "Africa/Cairo": "开罗 埃及 Egypt",
  "Africa/Johannesburg": "约翰内斯堡 南非 South Africa",
  "UTC": "协调世界时 格林威治 GMT",
};

const FALLBACK_ZONES = Object.keys(TZ_ALIASES);

function computeUtcOffset(timeZone: string): string {
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone,
      timeZoneName: "shortOffset",
    }).formatToParts(new Date());
    const tzPart = parts.find((p) => p.type === "timeZoneName")?.value ?? "UTC";
    return tzPart.replace("GMT", "UTC");
  } catch {
    return "UTC";
  }
}

export function TimezoneCombobox({ value, onChange }: TimezoneComboboxProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const containerRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const listId = useId();

  const allOptions = useMemo<TimezoneOption[]>(() => {
    const intlAny = Intl as unknown as {
      supportedValuesOf?: (key: string) => string[];
    };
    let zones: string[];
    try {
      zones =
        typeof intlAny.supportedValuesOf === "function"
          ? intlAny.supportedValuesOf("timeZone")
          : FALLBACK_ZONES;
    } catch {
      zones = FALLBACK_ZONES;
    }

    if (!zones.includes("UTC")) zones = ["UTC", ...zones];

    return zones.map((id) => {
      const alias = TZ_ALIASES[id] ?? "";
      const offset = computeUtcOffset(id);
      return {
        id,
        alias,
        offset,
        searchKey: `${id} ${alias} ${offset}`.toLowerCase(),
      };
    });
  }, []);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) {
      // Prioritize well-known timezones first when search is empty
      const priority = allOptions.filter((o) => o.alias.length > 0);
      const rest = allOptions.filter((o) => o.alias.length === 0);
      return [...priority, ...rest].slice(0, 120);
    }
    return allOptions.filter((o) => o.searchKey.includes(q)).slice(0, 120);
  }, [allOptions, query]);

  useEffect(() => {
    if (!open) return;
    setActiveIndex(0);
    const id = requestAnimationFrame(() => searchInputRef.current?.focus());

    const handleOutside = (e: PointerEvent) => {
      if (!containerRef.current?.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("pointerdown", handleOutside);
    return () => {
      cancelAnimationFrame(id);
      document.removeEventListener("pointerdown", handleOutside);
    };
  }, [open]);

  const currentOption = useMemo(
    () => allOptions.find((o) => o.id === value),
    [allOptions, value]
  );

  const selectOption = (tz: string) => {
    onChange(tz);
    setQuery("");
    setOpen(false);
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (!open) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActiveIndex((i) => Math.min(filtered.length - 1, i + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActiveIndex((i) => Math.max(0, i - 1));
    } else if (e.key === "Enter" && filtered[activeIndex]) {
      e.preventDefault();
      selectOption(filtered[activeIndex].id);
    }
  };

  return (
    <div ref={containerRef} className="relative" onKeyDown={handleKeyDown}>
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => setOpen((v) => !v)}
        className="veil-input font-mono-code flex items-center justify-between gap-2 text-left cursor-pointer"
      >
        <span className="truncate">
          {value || "选择时区"}
          {currentOption ? ` (${currentOption.offset})` : ""}
        </span>
        <ChevronDown className="w-3.5 h-3.5 text-[#8a8f98] shrink-0" />
      </button>

      {open && (
        <div
          className="absolute left-0 right-0 mt-1 z-30 rounded-lg border shadow-xl overflow-hidden"
          style={{
            backgroundColor: "var(--surface-3)",
            borderColor: "var(--hairline-strong)",
          }}
        >
          <div
            className="flex items-center gap-2 px-2.5 py-2 border-b"
            style={{ borderColor: "var(--hairline)" }}
          >
            <Search className="w-3.5 h-3.5 text-[#62666d] shrink-0" />
            <input
              ref={searchInputRef}
              type="text"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setActiveIndex(0);
              }}
              placeholder="搜索城市 / IANA / UTC+8..."
              className="w-full bg-transparent text-[12px] text-[#f7f8f8] outline-none placeholder:text-[#62666d]"
            />
          </div>

          <ul
            id={listId}
            role="listbox"
            className="max-h-52 overflow-y-auto py-1 text-[12px]"
          >
            {filtered.length === 0 ? (
              <li className="px-3 py-2 text-[#8a8f98]">无匹配时区</li>
            ) : (
              filtered.map((opt, idx) => {
                const isSelected = opt.id === value;
                const isActive = idx === activeIndex;
                return (
                  <li key={opt.id} role="option" aria-selected={isSelected}>
                    <button
                      type="button"
                      onClick={() => selectOption(opt.id)}
                      onMouseEnter={() => setActiveIndex(idx)}
                      className="w-full px-3 py-1.5 text-left flex items-center justify-between gap-2 cursor-pointer"
                      style={{
                        backgroundColor: isActive
                          ? "var(--surface-4)"
                          : "transparent",
                        color: isSelected ? "#828fff" : "var(--ink)",
                      }}
                    >
                      <span className="truncate font-mono-code">{opt.id}</span>
                      <span className="text-[11px] text-[#8a8f98] shrink-0">
                        {opt.alias ? `${opt.alias.split(" ")[0]} · ` : ""}
                        {opt.offset}
                      </span>
                    </button>
                  </li>
                );
              })
            )}
          </ul>
        </div>
      )}
    </div>
  );
}
