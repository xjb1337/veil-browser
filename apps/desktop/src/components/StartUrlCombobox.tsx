import { ChevronDown } from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState } from "react";

interface StartUrlComboboxProps {
  value: string;
  onChange: (url: string) => void;
}

interface StartUrlPreset {
  label: string;
  url: string;
}

const START_URL_PRESETS: StartUrlPreset[] = [
  { label: "空白页", url: "about:blank" },
  { label: "Google", url: "https://www.google.com/" },
  { label: "Amazon", url: "https://www.amazon.com/" },
  { label: "TikTok", url: "https://www.tiktok.com/" },
  { label: "X (Twitter)", url: "https://x.com/" },
  { label: "YouTube", url: "https://www.youtube.com/" },
  { label: "GitHub", url: "https://github.com/" },
  { label: "BrowserScan 指纹检测", url: "https://www.browserscan.net/" },
];

export function StartUrlCombobox({ value, onChange }: StartUrlComboboxProps) {
  const [open, setOpen] = useState(false);
  const [showAll, setShowAll] = useState(true);
  const containerRef = useRef<HTMLDivElement>(null);
  const listId = useId();

  const filtered = useMemo(() => {
    const q = value.trim().toLowerCase();
    if (showAll || !q) return START_URL_PRESETS;
    const matches = START_URL_PRESETS.filter(
      (p) =>
        p.label.toLowerCase().includes(q) || p.url.toLowerCase().includes(q)
    );
    return matches.length > 0 ? matches : START_URL_PRESETS;
  }, [value, showAll]);

  useEffect(() => {
    if (!open) return;
    const handleOutside = (e: PointerEvent) => {
      if (!containerRef.current?.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("pointerdown", handleOutside);
    return () => document.removeEventListener("pointerdown", handleOutside);
  }, [open]);

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (open && e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
    }
  };

  return (
    <div ref={containerRef} className="relative" onKeyDown={handleKeyDown}>
      <div className="relative flex items-center">
        <input
          type="text"
          role="combobox"
          aria-expanded={open}
          aria-controls={listId}
          aria-autocomplete="list"
          value={value}
          onFocus={() => {
            setShowAll(true);
            setOpen(true);
          }}
          onChange={(e) => {
            setShowAll(false);
            onChange(e.target.value);
            if (!open) setOpen(true);
          }}
          placeholder="选择或输入起始页 URL"
          className="veil-input pr-8"
        />
        <button
          type="button"
          tabIndex={-1}
          aria-label="展开起始页预设"
          onClick={() => {
            setShowAll(true);
            setOpen((v) => !v);
          }}
          className="absolute right-2 p-1 text-[#8a8f98] hover:text-[#f7f8f8] cursor-pointer"
        >
          <ChevronDown className="w-3.5 h-3.5" />
        </button>
      </div>

      {open && (
        <ul
          id={listId}
          role="listbox"
          className="absolute left-0 right-0 mt-1 z-30 max-h-56 overflow-y-auto rounded-lg border py-1 shadow-xl text-[12px]"
          style={{
            backgroundColor: "var(--surface-3)",
            borderColor: "var(--hairline-strong)",
          }}
        >
          {filtered.map((preset) => {
            const selected = value.trim() === preset.url;
            return (
              <li key={preset.url} role="option" aria-selected={selected}>
                <button
                  type="button"
                  onClick={() => {
                    onChange(preset.url);
                    setOpen(false);
                  }}
                  className="w-full px-3 py-1.5 text-left flex items-center justify-between gap-2 hover:bg-[#191a1b] cursor-pointer"
                  style={{
                    color: selected ? "#828fff" : "var(--ink)",
                  }}
                >
                  <span className="font-medium shrink-0">{preset.label}</span>
                  <span className="font-mono-code text-[11px] text-[#8a8f98] truncate">
                    {preset.url}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
