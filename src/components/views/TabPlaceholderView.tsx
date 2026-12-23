import { TabIcon } from "../Icons";
import type { AppTabId } from "../navigation";

export interface TabPlaceholderViewProps {
  tabId: Exclude<AppTabId, "download">;
  headline: string;
  summary: string;
  roadmapHint: string;
  highlights: readonly string[];
  onGoToDownload: () => void;
}

export function TabPlaceholderView({
  tabId,
  headline,
  summary,
  roadmapHint,
  highlights,
  onGoToDownload,
}: TabPlaceholderViewProps) {
  return (
    <div className="view-stack">
      <section className="card placeholder-card">
        <div className="placeholder-icon-wrap" aria-hidden="true">
          <TabIcon tabId={tabId} className="placeholder-icon" />
        </div>

        <span className="eyebrow">{roadmapHint}</span>
        <h2 className="placeholder-headline">{headline}</h2>
        <p className="muted placeholder-summary">{summary}</p>

        <ul className="placeholder-highlights">
          {highlights.map((item) => (
            <li key={item}>{item}</li>
          ))}
        </ul>

        <div className="placeholder-actions">
          <button type="button" className="secondary-btn" onClick={onGoToDownload}>
            Kembali ke Tab Download
          </button>
        </div>
      </section>
    </div>
  );
}
