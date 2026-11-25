import { useEffect, useMemo, useState } from "react";
import {
  ArrowDownIcon,
  ArrowUpIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  CloseIcon,
  EditIcon,
  PlusIcon,
  TrashIcon,
  TreeIcon,
} from "./Icons";
import { Button } from "./ui";
import { cn } from "../lib/cn";
import { interpolate, useI18n } from "../lib/i18n";
import type { Feature, Roadmap, SubFeature } from "../lib/types";

interface FeatureTreeEditorProps {
  roadmap: Roadmap;
  onChange: (next: Roadmap) => void;
  saveState?: "idle" | "saving" | "saved" | "error";
  taskCountByFeatureName?: Map<string, number>;
  readOnly?: boolean;
}

/**
 * Clean, readable, and fully editable hierarchical Tree View for Features & Sub-features.
 * Supports inline editing, adding, deleting, reordering, expand/collapse, and search filtering.
 */
export function FeatureTreeEditor({
  roadmap,
  onChange,
  saveState = "idle",
  taskCountByFeatureName,
  readOnly = false,
}: FeatureTreeEditorProps) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});

  // Editing states
  const [editingTitle, setEditingTitle] = useState(false);
  const [titleDraft, setTitleDraft] = useState(roadmap.title);

  const [editingFeatureIdx, setEditingFeatureIdx] = useState<number | null>(null);
  const [featureNameDraft, setFeatureNameDraft] = useState("");
  const [featureSummaryDraft, setFeatureSummaryDraft] = useState("");

  const [editingSubKey, setEditingSubKey] = useState<string | null>(null);
  const [subNameDraft, setSubNameDraft] = useState("");
  const [subSummaryDraft, setSubSummaryDraft] = useState("");

  const [addingFeature, setAddingFeature] = useState(false);
  const [newFeatureName, setNewFeatureName] = useState("");
  const [newFeatureSummary, setNewFeatureSummary] = useState("");

  const [addingSubForFeature, setAddingSubForFeature] = useState<string | null>(null);
  const [newSubName, setNewSubName] = useState("");
  const [newSubSummary, setNewSubSummary] = useState("");

  useEffect(() => {
    setTitleDraft(roadmap.title);
  }, [roadmap.title]);

  const byParent = useMemo(() => {
    const map = new Map<string, SubFeature[]>();
    for (const s of roadmap.subFeatures) {
      const list = map.get(s.parentName) ?? [];
      list.push(s);
      map.set(s.parentName, list);
    }
    return map;
  }, [roadmap.subFeatures]);

  const normalizedQuery = query.trim().toLowerCase();

  const visibleFeatures = useMemo(() => {
    return roadmap.features
      .map((f, index) => ({ feature: f, index, subs: byParent.get(f.name) ?? [] }))
      .filter(({ feature, subs }) => {
        if (!normalizedQuery) return true;
        const featMatch =
          feature.name.toLowerCase().includes(normalizedQuery) ||
          (feature.summary || "").toLowerCase().includes(normalizedQuery);
        const subMatch = subs.some(
          (s) =>
            s.name.toLowerCase().includes(normalizedQuery) ||
            (s.summary || "").toLowerCase().includes(normalizedQuery),
        );
        return featMatch || subMatch;
      });
  }, [roadmap.features, byParent, normalizedQuery]);

  const setAllCollapsed = (value: boolean) => {
    const next: Record<string, boolean> = {};
    for (const f of roadmap.features) next[f.name] = value;
    setCollapsed(next);
  };

  /* --- Mutations --- */

  const commitTitle = () => {
    const clean = titleDraft.trim();
    if (clean && clean !== roadmap.title) {
      onChange({ ...roadmap, title: clean });
    } else {
      setTitleDraft(roadmap.title);
    }
    setEditingTitle(false);
  };

  const startEditFeature = (idx: number, f: Feature) => {
    setEditingFeatureIdx(idx);
    setFeatureNameDraft(f.name);
    setFeatureSummaryDraft(f.summary ?? "");
  };

  const commitFeatureEdit = (idx: number) => {
    const target = roadmap.features[idx];
    if (!target) return;
    const cleanName = featureNameDraft.trim();
    if (!cleanName) return;
    const cleanSummary = featureSummaryDraft.trim();

    const oldName = target.name;
    // Prevent duplicate feature names
    const duplicate = roadmap.features.some((f, i) => i !== idx && f.name.toLowerCase() === cleanName.toLowerCase());
    if (duplicate) return;

    const nextFeatures = roadmap.features.map((f, i) =>
      i === idx ? { ...f, name: cleanName, summary: cleanSummary } : f,
    );
    const nextSubs = roadmap.subFeatures.map((s) =>
      s.parentName === oldName ? { ...s, parentName: cleanName } : s,
    );
    onChange({ ...roadmap, features: nextFeatures, subFeatures: nextSubs });
    setEditingFeatureIdx(null);
  };

  const deleteFeature = (idx: number) => {
    const target = roadmap.features[idx];
    if (!target) return;
    onChange({
      ...roadmap,
      features: roadmap.features.filter((_, i) => i !== idx),
      subFeatures: roadmap.subFeatures.filter((s) => s.parentName !== target.name),
    });
  };

  const moveFeature = (idx: number, dir: -1 | 1) => {
    const targetIdx = idx + dir;
    if (targetIdx < 0 || targetIdx >= roadmap.features.length) return;
    const next = [...roadmap.features];
    const [moved] = next.splice(idx, 1);
    next.splice(targetIdx, 0, moved);
    onChange({ ...roadmap, features: next });
  };

  const addFeature = () => {
    const cleanName = newFeatureName.trim();
    if (!cleanName) return;
    if (roadmap.features.some((f) => f.name.toLowerCase() === cleanName.toLowerCase())) return;
    const nextFeature: Feature = {
      id: typeof crypto !== "undefined" && crypto.randomUUID ? crypto.randomUUID() : `f-${Date.now()}`,
      name: cleanName,
      summary: newFeatureSummary.trim(),
    };
    onChange({
      ...roadmap,
      features: [...roadmap.features, nextFeature],
    });
    setNewFeatureName("");
    setNewFeatureSummary("");
    setAddingFeature(false);
  };

  const addSubFeature = (parentName: string) => {
    const cleanName = newSubName.trim();
    if (!cleanName) return;
    const nextSub: SubFeature = {
      name: cleanName,
      summary: newSubSummary.trim(),
      parentName,
    };
    onChange({
      ...roadmap,
      subFeatures: [...roadmap.subFeatures, nextSub],
    });
    setCollapsed((prev) => ({ ...prev, [parentName]: false }));
    setNewSubName("");
    setNewSubSummary("");
    setAddingSubForFeature(null);
  };

  const startEditSub = (parentName: string, subIndex: number, s: SubFeature) => {
    setEditingSubKey(`${parentName}::${subIndex}`);
    setSubNameDraft(s.name);
    setSubSummaryDraft(s.summary ?? "");
  };

  const commitSubEdit = (parentName: string, subIndex: number) => {
    const cleanName = subNameDraft.trim();
    if (!cleanName) return;
    const cleanSummary = subSummaryDraft.trim();

    let count = 0;
    const nextSubs = roadmap.subFeatures.map((s) => {
      if (s.parentName !== parentName) return s;
      const isTarget = count === subIndex;
      count += 1;
      return isTarget ? { ...s, name: cleanName, summary: cleanSummary } : s;
    });
    onChange({ ...roadmap, subFeatures: nextSubs });
    setEditingSubKey(null);
  };

  const deleteSub = (parentName: string, subIndex: number) => {
    let count = 0;
    const nextSubs = roadmap.subFeatures.filter((s) => {
      if (s.parentName !== parentName) return true;
      const keep = count !== subIndex;
      count += 1;
      return keep;
    });
    onChange({ ...roadmap, subFeatures: nextSubs });
  };

  const moveSub = (parentName: string, subIndex: number, dir: -1 | 1) => {
    const subs = roadmap.subFeatures.filter((s) => s.parentName === parentName);
    const targetIdx = subIndex + dir;
    if (targetIdx < 0 || targetIdx >= subs.length) return;
    const [moved] = subs.splice(subIndex, 1);
    subs.splice(targetIdx, 0, moved);

    const others = roadmap.subFeatures.filter((s) => s.parentName !== parentName);
    onChange({ ...roadmap, subFeatures: [...others, ...subs] });
  };

  return (
    <div className="scrollbar-custom h-full overflow-y-auto px-4 py-5 sm:px-8 sm:py-6">
      <div className="mx-auto max-w-4xl space-y-5">
        {/* Toolbar: Filter + Expand/Collapse + Save State + Add Feature */}
        <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-xl border border-border bg-card p-3">
          <div className="flex min-w-[200px] flex-1 items-center gap-2">
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.roadmap.searchPlaceholder}
              className="h-8.5 w-full max-w-xs rounded-lg border border-border bg-background px-3 text-xs text-foreground placeholder:text-muted-foreground focus:border-primary focus:outline-none"
            />
            <button
              type="button"
              onClick={() => setAllCollapsed(false)}
              className="hidden cursor-pointer rounded-md px-2 py-1 text-xs font-medium text-muted-foreground hover:bg-accent hover:text-foreground sm:inline-flex"
            >
              {t.roadmap.expandAll}
            </button>
            <button
              type="button"
              onClick={() => setAllCollapsed(true)}
              className="hidden cursor-pointer rounded-md px-2 py-1 text-xs font-medium text-muted-foreground hover:bg-accent hover:text-foreground sm:inline-flex"
            >
              {t.roadmap.collapseAll}
            </button>
          </div>

          <div className="flex items-center gap-2.5">
            {saveState === "saving" && <span className="text-xs text-muted-foreground">{t.roadmap.savingTree}</span>}
            {saveState === "saved" && <span className="text-xs font-medium text-success">{t.roadmap.savedTree}</span>}
            {saveState === "error" && <span className="text-xs font-medium text-destructive">{t.roadmap.saveTreeError}</span>}
            {!readOnly && (
              <Button
                type="button"
                size="sm"
                variant="primary"
                onClick={() => setAddingFeature(true)}
              >
                <PlusIcon className="size-3.5" />
                <span>{t.roadmap.addFeature}</span>
              </Button>
            )}
          </div>
        </div>

        {/* Root Product Node */}
        <div className="rounded-xl border border-primary/35 bg-card p-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex min-w-0 flex-1 items-center gap-2.5">
              <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/12 text-primary">
                <TreeIcon className="size-4" />
              </span>
              {editingTitle && !readOnly ? (
                <div className="flex flex-1 flex-wrap items-center gap-2">
                  <input
                    autoFocus
                    value={titleDraft}
                    onChange={(e) => setTitleDraft(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") commitTitle();
                      if (e.key === "Escape") {
                        setTitleDraft(roadmap.title);
                        setEditingTitle(false);
                      }
                    }}
                    aria-label={t.roadmap.productTitleLabel}
                    className="h-8.5 min-w-[220px] flex-1 rounded-lg border border-primary/50 bg-background px-2.5 text-sm font-bold text-foreground focus:outline-none"
                  />
                  <Button type="button" size="sm" onClick={commitTitle}>
                    <CheckIcon className="size-3.5" />
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    onClick={() => {
                      setTitleDraft(roadmap.title);
                      setEditingTitle(false);
                    }}
                  >
                    <CloseIcon className="size-3.5" />
                  </Button>
                </div>
              ) : (
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-[10px] font-semibold uppercase tracking-wider text-primary">
                      {t.roadmap.rootSubtitle}
                    </span>
                    <span className="font-mono text-[11px] text-muted-foreground tabular-nums">
                      · {interpolate(t.roadmap.featuresCount, { features: roadmap.features.length, subs: roadmap.subFeatures.length })}
                    </span>
                  </div>
                  <div className="mt-0.5 flex items-center gap-2">
                    <h2 className="text-base font-bold text-foreground">{roadmap.title}</h2>
                    {!readOnly && (
                      <button
                        type="button"
                        onClick={() => setEditingTitle(true)}
                        aria-label={t.roadmap.editItem}
                        className="cursor-pointer rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground"
                      >
                        <EditIcon className="size-3.5" />
                      </button>
                    )}
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>

        {/* New Feature Inline Composer */}
        {addingFeature && !readOnly && (
          <div className="rounded-xl border border-primary/50 bg-card p-4 shadow-xs">
            <div className="space-y-2.5">
              <input
                autoFocus
                value={newFeatureName}
                onChange={(e) => setNewFeatureName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    addFeature();
                  }
                  if (e.key === "Escape") setAddingFeature(false);
                }}
                placeholder={t.roadmap.featureTitlePlaceholder}
                className="h-9 w-full rounded-lg border border-border bg-background px-3 text-sm font-semibold text-foreground focus:border-primary focus:outline-none"
              />
              <textarea
                value={newFeatureSummary}
                onChange={(e) => setNewFeatureSummary(e.target.value)}
                rows={2}
                placeholder={t.roadmap.featureSummaryPlaceholder}
                className="w-full resize-none rounded-lg border border-border bg-background px-3 py-2 text-xs leading-relaxed text-foreground focus:border-primary focus:outline-none"
              />
              <div className="flex items-center justify-end gap-2">
                <Button type="button" size="sm" variant="ghost" onClick={() => setAddingFeature(false)}>
                  {t.roadmap.cancelEdit}
                </Button>
                <Button type="button" size="sm" onClick={addFeature} disabled={!newFeatureName.trim()}>
                  {t.roadmap.saveItem}
                </Button>
              </div>
            </div>
          </div>
        )}

        {/* Feature Tree Branches */}
        {visibleFeatures.length === 0 ? (
          <div className="rounded-xl border border-dashed border-border bg-card p-8 text-center text-sm text-muted-foreground">
            {t.roadmap.emptyTree}
          </div>
        ) : (
          <div className="relative space-y-3 pl-3 sm:pl-5">
            {/* Root vertical trunk */}
            <div className="pointer-events-none absolute top-0 bottom-5 left-1.5 w-px bg-border sm:left-2.5" aria-hidden="true" />

            {visibleFeatures.map(({ feature, index, subs }) => {
              const isCollapsed = !!collapsed[feature.name];
              const isEditingThis = editingFeatureIdx === index;
              const taskCount = taskCountByFeatureName?.get(feature.name) ?? 0;

              return (
                <div key={feature.id || `${feature.name}-${index}`} className="relative">
                  {/* Horizontal connector from root trunk to feature card */}
                  <div
                    className="pointer-events-none absolute top-6 -left-1.5 h-px w-2.5 bg-border sm:-left-2.5 sm:w-3.5"
                    aria-hidden="true"
                  />

                  <div className="rounded-xl border border-border bg-card transition-colors hover:border-primary/35">
                    {/* Feature Row */}
                    <div className="p-3.5 sm:p-4">
                      {isEditingThis ? (
                        <div className="space-y-2.5">
                          <input
                            autoFocus
                            value={featureNameDraft}
                            onChange={(e) => setFeatureNameDraft(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter" && !e.shiftKey) {
                                e.preventDefault();
                                commitFeatureEdit(index);
                              }
                              if (e.key === "Escape") setEditingFeatureIdx(null);
                            }}
                            placeholder={t.roadmap.featureTitlePlaceholder}
                            className="h-9 w-full rounded-lg border border-primary/50 bg-background px-3 text-sm font-semibold text-foreground focus:outline-none"
                          />
                          <textarea
                            value={featureSummaryDraft}
                            onChange={(e) => setFeatureSummaryDraft(e.target.value)}
                            rows={2}
                            placeholder={t.roadmap.featureSummaryPlaceholder}
                            className="w-full resize-none rounded-lg border border-border bg-background px-3 py-2 text-xs leading-relaxed text-foreground focus:border-primary focus:outline-none"
                          />
                          <div className="flex items-center justify-end gap-2">
                            <Button type="button" size="sm" variant="ghost" onClick={() => setEditingFeatureIdx(null)}>
                              {t.roadmap.cancelEdit}
                            </Button>
                            <Button
                              type="button"
                              size="sm"
                              onClick={() => commitFeatureEdit(index)}
                              disabled={!featureNameDraft.trim()}
                            >
                              {t.roadmap.saveItem}
                            </Button>
                          </div>
                        </div>
                      ) : (
                        <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
                          <div className="flex min-w-0 flex-1 items-start gap-2.5">
                            <button
                              type="button"
                              onClick={() =>
                                setCollapsed((prev) => ({ ...prev, [feature.name]: !prev[feature.name] }))
                              }
                              aria-expanded={!isCollapsed}
                              className="mt-0.5 flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-md border border-border bg-surface text-muted-foreground hover:text-foreground"
                            >
                              {isCollapsed ? (
                                <ChevronRightIcon className="size-3.5" />
                              ) : (
                                <ChevronDownIcon className="size-3.5" />
                              )}
                            </button>

                            <div className="min-w-0 flex-1">
                              <div className="flex flex-wrap items-center gap-2">
                                <span className="rounded bg-primary/12 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-primary tabular-nums">
                                  F{index + 1}
                                </span>
                                <h3 className="text-sm font-semibold leading-snug text-foreground">{feature.name}</h3>
                                <span className="rounded-md bg-surface px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground tabular-nums">
                                  {subs.length}
                                </span>
                                {taskCount > 0 && (
                                  <span className="rounded-md border border-success/35 bg-success/10 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-success tabular-nums">
                                    {interpolate(t.roadmap.tasksBadge, { count: taskCount })}
                                  </span>
                                )}
                              </div>
                              {feature.summary && (
                                <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">{feature.summary}</p>
                              )}
                            </div>
                          </div>

                          {!readOnly && (
                            <div className="flex shrink-0 flex-wrap items-center gap-1 pl-8 sm:pl-0">
                              <button
                                type="button"
                                onClick={() => {
                                  setCollapsed((prev) => ({ ...prev, [feature.name]: false }));
                                  setAddingSubForFeature(feature.name);
                                  setNewSubName("");
                                  setNewSubSummary("");
                                }}
                                className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-md border border-border bg-surface px-2 text-[11px] font-medium text-foreground hover:border-primary/40 hover:text-primary"
                              >
                                <PlusIcon className="size-3" />
                                <span>{t.roadmap.addSubFeature}</span>
                              </button>
                              <button
                                type="button"
                                onClick={() => moveFeature(index, -1)}
                                disabled={index === 0}
                                title={t.roadmap.moveUp}
                                aria-label={t.roadmap.moveUp}
                                className="flex size-7 cursor-pointer items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30"
                              >
                                <ArrowUpIcon className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={() => moveFeature(index, 1)}
                                disabled={index === roadmap.features.length - 1}
                                title={t.roadmap.moveDown}
                                aria-label={t.roadmap.moveDown}
                                className="flex size-7 cursor-pointer items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30"
                              >
                                <ArrowDownIcon className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={() => startEditFeature(index, feature)}
                                title={t.roadmap.editItem}
                                aria-label={t.roadmap.editItem}
                                className="flex size-7 cursor-pointer items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
                              >
                                <EditIcon className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={() => deleteFeature(index)}
                                title={t.roadmap.deleteItem}
                                aria-label={t.roadmap.deleteItem}
                                className="flex size-7 cursor-pointer items-center justify-center rounded-md text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
                              >
                                <TrashIcon className="size-3.5" />
                              </button>
                            </div>
                          )}
                        </div>
                      )}
                    </div>

                    {/* Nested Sub-features Tree */}
                    {!isCollapsed && (
                      <div className="border-t border-border/70 bg-surface/35 px-3.5 py-3 sm:px-4">
                        <div className="relative space-y-2 pl-5 sm:pl-7">
                          <div
                            className="pointer-events-none absolute top-0 bottom-4 left-2 w-px bg-border sm:left-3"
                            aria-hidden="true"
                          />

                          {subs.length === 0 && addingSubForFeature !== feature.name ? (
                            <p className="py-1 text-xs italic text-muted-foreground">{t.roadmap.emptySubFeatures}</p>
                          ) : (
                            subs.map((sub, subIdx) => {
                              const subKey = `${feature.name}::${subIdx}`;
                              const editingThisSub = editingSubKey === subKey;
                              return (
                                <div key={`${sub.id || sub.name}-${subIdx}`} className="relative">
                                  <div
                                    className="pointer-events-none absolute top-4 -left-3 h-px w-3 bg-border sm:-left-4 sm:w-4"
                                    aria-hidden="true"
                                  />
                                  <div className="rounded-lg border border-border bg-card px-3 py-2.5">
                                    {editingThisSub ? (
                                      <div className="space-y-2">
                                        <input
                                          autoFocus
                                          value={subNameDraft}
                                          onChange={(e) => setSubNameDraft(e.target.value)}
                                          onKeyDown={(e) => {
                                            if (e.key === "Enter" && !e.shiftKey) {
                                              e.preventDefault();
                                              commitSubEdit(feature.name, subIdx);
                                            }
                                            if (e.key === "Escape") setEditingSubKey(null);
                                          }}
                                          placeholder={t.roadmap.subFeatureTitlePlaceholder}
                                          className="h-8 w-full rounded-md border border-primary/50 bg-background px-2.5 text-xs font-semibold text-foreground focus:outline-none"
                                        />
                                        <textarea
                                          value={subSummaryDraft}
                                          onChange={(e) => setSubSummaryDraft(e.target.value)}
                                          rows={2}
                                          placeholder={t.roadmap.subFeatureSummaryPlaceholder}
                                          className="w-full resize-none rounded-md border border-border bg-background px-2.5 py-1.5 text-xs leading-relaxed text-foreground focus:border-primary focus:outline-none"
                                        />
                                        <div className="flex items-center justify-end gap-2">
                                          <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            onClick={() => setEditingSubKey(null)}
                                          >
                                            {t.roadmap.cancelEdit}
                                          </Button>
                                          <Button
                                            type="button"
                                            size="sm"
                                            onClick={() => commitSubEdit(feature.name, subIdx)}
                                            disabled={!subNameDraft.trim()}
                                          >
                                            {t.roadmap.saveItem}
                                          </Button>
                                        </div>
                                      </div>
                                    ) : (
                                      <div className="flex items-start justify-between gap-2">
                                        <div className="min-w-0 flex-1">
                                          <div className="flex flex-wrap items-center gap-2">
                                            <span className="size-1.5 shrink-0 rounded-full bg-success" />
                                            <span className="font-mono text-[10px] font-semibold text-muted-foreground tabular-nums">
                                              F{index + 1}.{subIdx + 1}
                                            </span>
                                            <span className="text-xs font-semibold leading-snug text-foreground">
                                              {sub.name}
                                            </span>
                                          </div>
                                          {sub.summary && (
                                            <p className="mt-1 pl-3.5 text-xs leading-relaxed text-muted-foreground">
                                              {sub.summary}
                                            </p>
                                          )}
                                        </div>

                                        {!readOnly && (
                                          <div className="flex shrink-0 items-center gap-0.5">
                                            <button
                                              type="button"
                                              onClick={() => moveSub(feature.name, subIdx, -1)}
                                              disabled={subIdx === 0}
                                              title={t.roadmap.moveUp}
                                              aria-label={t.roadmap.moveUp}
                                              className="flex size-6.5 cursor-pointer items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30"
                                            >
                                              <ArrowUpIcon className="size-3" />
                                            </button>
                                            <button
                                              type="button"
                                              onClick={() => moveSub(feature.name, subIdx, 1)}
                                              disabled={subIdx === subs.length - 1}
                                              title={t.roadmap.moveDown}
                                              aria-label={t.roadmap.moveDown}
                                              className="flex size-6.5 cursor-pointer items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30"
                                            >
                                              <ArrowDownIcon className="size-3" />
                                            </button>
                                            <button
                                              type="button"
                                              onClick={() => startEditSub(feature.name, subIdx, sub)}
                                              title={t.roadmap.editItem}
                                              aria-label={t.roadmap.editItem}
                                              className="flex size-6.5 cursor-pointer items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground"
                                            >
                                              <EditIcon className="size-3" />
                                            </button>
                                            <button
                                              type="button"
                                              onClick={() => deleteSub(feature.name, subIdx)}
                                              title={t.roadmap.deleteItem}
                                              aria-label={t.roadmap.deleteItem}
                                              className="flex size-6.5 cursor-pointer items-center justify-center rounded text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
                                            >
                                              <TrashIcon className="size-3" />
                                            </button>
                                          </div>
                                        )}
                                      </div>
                                    )}
                                  </div>
                                </div>
                              );
                            })
                          )}

                          {/* New Sub-feature Inline Form */}
                          {addingSubForFeature === feature.name && !readOnly && (
                            <div className="relative">
                              <div
                                className="pointer-events-none absolute top-4 -left-3 h-px w-3 bg-primary/50 sm:-left-4 sm:w-4"
                                aria-hidden="true"
                              />
                              <div className="space-y-2 rounded-lg border border-primary/50 bg-card p-3">
                                <input
                                  autoFocus
                                  value={newSubName}
                                  onChange={(e) => setNewSubName(e.target.value)}
                                  onKeyDown={(e) => {
                                    if (e.key === "Enter" && !e.shiftKey) {
                                      e.preventDefault();
                                      addSubFeature(feature.name);
                                    }
                                    if (e.key === "Escape") setAddingSubForFeature(null);
                                  }}
                                  placeholder={t.roadmap.subFeatureTitlePlaceholder}
                                  className="h-8 w-full rounded-md border border-border bg-background px-2.5 text-xs font-semibold text-foreground focus:border-primary focus:outline-none"
                                />
                                <textarea
                                  value={newSubSummary}
                                  onChange={(e) => setNewSubSummary(e.target.value)}
                                  rows={2}
                                  placeholder={t.roadmap.subFeatureSummaryPlaceholder}
                                  className="w-full resize-none rounded-md border border-border bg-background px-2.5 py-1.5 text-xs leading-relaxed text-foreground focus:border-primary focus:outline-none"
                                />
                                <div className="flex items-center justify-end gap-2">
                                  <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => setAddingSubForFeature(null)}
                                  >
                                    {t.roadmap.cancelEdit}
                                  </Button>
                                  <Button
                                    type="button"
                                    size="sm"
                                    onClick={() => addSubFeature(feature.name)}
                                    disabled={!newSubName.trim()}
                                  >
                                    {t.roadmap.saveItem}
                                  </Button>
                                </div>
                              </div>
                            </div>
                          )}
                        </div>
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
