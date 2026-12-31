import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { Icon } from "./icons";

/** `hint` is shown beside the name, and found by typing too. */
export interface Option {
  id: string;
  name: string;
  hint?: string;
}

/**
 * A dropdown that opens in place. The window is only as big as what's in it, so a list floating
 * over it would be cut off, and the system's own doesn't look like SkyShot.
 */
export function Select({ label, value, set, options }: { label: string; value: string; set: (id: string) => void; options: Option[] }) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [at, setAt] = useState(0);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  const long = options.length > 8;
  const words = q.trim().toLowerCase();
  const shown = options.filter((o) => `${o.name} ${o.hint ?? ""}`.toLowerCase().includes(words));

  const show = () => {
    setQ("");
    setAt(Math.max(0, options.findIndex((o) => o.id === value)));
    setOpen(true);
  };
  const hide = () => {
    setOpen(false);
    button.current?.focus();
  };
  const pick = (o?: Option) => {
    if (!o) return;
    if (o.id !== value) set(o.id);
    hide();
  };

  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    addEventListener("pointerdown", away);
    return () => removeEventListener("pointerdown", away);
  }, [open]);

  // It opens with the choice of now in the middle, where its neighbours show too.
  useLayoutEffect(() => {
    const box = list.current;
    const row = box?.children[at] as HTMLElement | undefined;
    if (box && row) box.scrollTop += row.getBoundingClientRect().top - box.getBoundingClientRect().top - (box.clientHeight - row.offsetHeight) / 2;
  }, [open]);

  useEffect(() => {
    if (open) list.current?.children[at]?.scrollIntoView({ block: "nearest" });
  }, [open, at, q]);

  const key = (e: React.KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!open) {
      if (!step) return;
      show();
    } else if (step) setAt(Math.min(Math.max(at + step, 0), Math.max(shown.length - 1, 0)));
    else if (e.key === "Enter") pick(shown[at]);
    // Only the list closes, not the card around it.
    else if (e.key === "Escape") hide();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  const now = options.find((o) => o.id === value);
  const active = open && shown[at] ? `${id}-${at}` : undefined;
  return (
    <div className={`select ${open ? "open" : ""}`} ref={root} onKeyDown={key} onBlur={(e) => e.relatedTarget && !root.current?.contains(e.relatedTarget) && setOpen(false)}>
      <button type="button" ref={button} role="combobox" aria-label={label} aria-haspopup="listbox" aria-expanded={open} aria-controls={open ? id : undefined} aria-activedescendant={long ? undefined : active} onClick={() => (open ? hide() : show())}>
        <span>{now?.name}{now?.hint && <small>{now.hint}</small>}</span>
        <Icon name="down" size={14} />
      </button>
      {open && long && (
        <input autoFocus role="combobox" aria-label={`Find: ${label}`} aria-expanded aria-controls={id} aria-activedescendant={active} value={q} onChange={(e) => { setQ(e.target.value); setAt(0); }} placeholder="Type to find" spellCheck={false} />
      )}
      {open && (
        <div className="menu-list" role="listbox" id={id} aria-label={label} ref={list}>
          {shown.map((o, i) => (
            <button type="button" role="option" tabIndex={-1} key={o.id} id={`${id}-${i}`} aria-selected={o.id === value} className={i === at ? "on" : ""} onPointerMove={() => i !== at && setAt(i)} onClick={() => pick(o)}>
              <span>{o.name}{o.hint && <small>{o.hint}</small>}</span>
              {o.id === value && <Icon name="check" size={15} />}
            </button>
          ))}
          {!shown.length && <p className="note">Nothing by that name</p>}
        </div>
      )}
    </div>
  );
}
