import { Monitor, X } from "lucide-react";
import { GROUPS, VIEWS, type ViewId } from "../state/navigation";
import { isDemo } from "../api";
import { SIDEBAR_MESSAGES } from "../i18n/messages";
export function Sidebar({
  current,
  onNavigate,
  close,
}: {
  current: ViewId;
  onNavigate: (view: ViewId) => void;
  close: () => void;
}) {
  function link(id: ViewId) {
    const Icon = VIEWS[id].icon;
    return (
      <button
        key={id}
        className="nav-link"
        aria-current={current === id ? "page" : undefined}
        onClick={() => onNavigate(id)}
      >
        <Icon />
        {VIEWS[id].label}
      </button>
    );
  }
  return (
    <aside>
      <div className="brand">
        <img src="/mark.svg" alt="" />
        Cleanarator
        <button className="mobile" onClick={close} aria-label={SIDEBAR_MESSAGES.closeMenu}>
          <X />
        </button>
      </div>
      <nav aria-label={SIDEBAR_MESSAGES.navAriaLabel}>
        {GROUPS.map((group) => (
          <div key={group.label}>
            {group.label && <div className="caption">{group.label}</div>}
            {group.views.map(link)}
          </div>
        ))}
      </nav>
      <div className="device">
        <Monitor />
        <div>
          <strong>{isDemo ? "Windows 11" : "Windows"}</strong>
          <small>
            <i />
            {isDemo ? SIDEBAR_MESSAGES.demoMode : SIDEBAR_MESSAGES.localApp}
          </small>
        </div>
      </div>
    </aside>
  );
}
