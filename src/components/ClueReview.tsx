"use client";

import { useEffect, useId, useState } from "react";
import {
  alertText,
  type Demo,
  demonstrationOnly,
  expireWaiting,
  loadDemo,
  markOf,
  NOTHING_MATCHED,
  REVIEW_WINDOW_MIN,
  review,
  STATUS_TEXT,
  searchSummary,
} from "@/lib/clues/review";
import type { Alert, Description } from "@/lib/clues/schema";
import styles from "./ClueReview.module.css";

export type ClueReviewProps = {
  /** The only way out of this panel: ask for a look-again route to check. */
  onLookAgain: (alert: Alert) => void;
  /** Why "Look again" is off just now. */
  blocker?: string;
  /** The alert whose look-again route is in Review. */
  lookingAt?: string;
};

const wanted = (d: Description) =>
  d.items.map((i) => `${i.colour} ${i.item}`).join(", ");

const percent = (share: number) => Math.round(share * 100);

export function ClueReview(p: ClueReviewProps) {
  const [demo, setDemo] = useState<Demo | null>(null);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [chosen, setChosen] = useState(0);
  // One list of alerts for each search, so a decision survives a change of search.
  const [lists, setLists] = useState<Alert[][]>([]);
  const ids = useId();

  // biome-ignore lint/correctness/useExhaustiveDependencies: `attempt` asks again
  useEffect(() => {
    let cancelled = false;
    setFailed(false);
    loadDemo().then(
      (d) => {
        if (cancelled) return;
        setDemo(d);
        setLists(d.searches.map((s) => s.alerts));
      },
      (e) => {
        console.warn("Clue pictures unavailable", e);
        if (!cancelled) setFailed(true);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [attempt]);

  useEffect(() => {
    if (!demo) return;
    const timer = setTimeout(
      () => setLists((all) => all.map(expireWaiting)),
      REVIEW_WINDOW_MIN * 60_000,
    );
    return () => clearTimeout(timer);
  }, [demo]);

  if (failed)
    return (
      <div className={styles.clues}>
        <p role="alert">✖ The demo pictures could not be loaded.</p>
        <div className={styles.actions}>
          <button type="button" onClick={() => setAttempt((n) => n + 1)}>
            Try again
          </button>
        </div>
      </div>
    );
  const search = demo?.searches[chosen];
  if (!demo || !search)
    return <p className={styles.muted}>Loading pictures…</p>;
  const alerts = lists[chosen] ?? [];
  const [width, height] = demo.picture_px;
  const e = demo.evaluation;
  const measured = e?.finders[demo.finder];
  const decide = (id: string, decision: "confirmed" | "dismissed") =>
    setLists((all) =>
      all.map((list, i) => (i === chosen ? review(list, id, decision) : list)),
    );

  return (
    <div className={styles.clues}>
      <p className={styles.muted}>
        Made-up pictures drawn by code and a made-up description. The finder
        matches colour only: the item word comes from the description. These few
        pictures were picked for the demo.
      </p>
      {demonstrationOnly(e) && (
        <p className={styles.warning}>
          <span aria-hidden="true">⚠</span> <strong>Demonstration only.</strong>
        </p>
      )}
      {e && measured && (
        <p className={styles.muted}>
          Measured on {e.pictures} made-up pictures: found{" "}
          {percent(measured.found_share)}% of the items, with{" "}
          {Math.round(measured.false_alerts_per_100_pictures)} false alerts per
          100 pictures. Real pictures were not tried.
        </p>
      )}
      <label className={styles.field}>
        Made-up description
        <select
          value={chosen}
          onChange={(event) => setChosen(Number(event.target.value))}
        >
          {demo.searches.map((s, i) => (
            <option key={s.id} value={i}>
              {wanted(s.description)}
            </option>
          ))}
        </select>
      </label>
      <p className={styles.muted}>
        Looking for: {wanted(search.description)}. Last seen within{" "}
        {search.description.last_known.radius_m} m of home.
      </p>
      {alerts.length === 0 ? (
        <p role="status">{NOTHING_MATCHED}</p>
      ) : (
        <>
          <p role="status">{searchSummary(alerts)}</p>
          <p className={styles.muted}>
            An alert left waiting for {REVIEW_WINDOW_MIN} minutes is marked not
            reviewed. No drone moves unless you ask to look again and then
            approve the route.
          </p>
          <ul className={styles.list}>
            {alerts.map((a) => {
              const textId = `${ids}-${a.id}`;
              const box = search.boxes[a.id];
              return (
                <li
                  key={a.id}
                  className={styles.alert}
                  aria-labelledby={textId}
                >
                  <div className={styles.frame}>
                    {/* biome-ignore lint/performance/noImgElement: a tiny committed PNG, shown pixel for pixel */}
                    <img
                      src={a.picture}
                      width={width}
                      height={height}
                      alt={`Part of a made-up picture, with the ${a.colour} match marked`}
                    />
                    {box && (
                      <span
                        className={styles.mark}
                        style={markOf(box, demo.picture_px)}
                        data-mark
                        aria-hidden="true"
                      />
                    )}
                  </div>
                  <h3 id={textId} className={styles.text}>
                    {alertText(a)}
                  </h3>
                  <dl className={styles.facts}>
                    <dt>Confidence</dt>
                    <dd>
                      {percent(a.confidence)} of 100, the finder's own score,
                      not a chance of being right
                    </dd>
                    <dt>Place</dt>
                    <dd>
                      {a.place.lat.toFixed(5)}, {a.place.lon.toFixed(5)}
                    </dd>
                    <dt>Status</dt>
                    <dd>
                      <strong>{STATUS_TEXT[a.status]}</strong>
                    </dd>
                  </dl>
                  <div className={styles.actions}>
                    <button
                      type="button"
                      aria-pressed={a.status === "confirmed"}
                      aria-describedby={textId}
                      onClick={() => decide(a.id, "confirmed")}
                    >
                      Confirm
                    </button>
                    <button
                      type="button"
                      aria-pressed={a.status === "dismissed"}
                      aria-describedby={textId}
                      onClick={() => decide(a.id, "dismissed")}
                    >
                      Dismiss
                    </button>
                    <button
                      type="button"
                      aria-describedby={`${textId} ${textId}-replaces`}
                      disabled={!!p.blocker}
                      onClick={() => p.onLookAgain(a)}
                    >
                      Look again
                    </button>
                  </div>
                  <p id={`${textId}-replaces`} className={styles.muted}>
                    Look again replaces the route in Review, with its replay and
                    report.
                  </p>
                  {p.lookingAt === a.id && (
                    <p className={styles.muted}>
                      → Its look-again route is in Review.
                    </p>
                  )}
                </li>
              );
            })}
          </ul>
          {p.blocker && <p className={styles.muted}>{p.blocker}</p>}
        </>
      )}
    </div>
  );
}
