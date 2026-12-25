"use client";

import type { ValidationResult } from "@/lib/schema/validation";
import { summary, toBadges } from "@/lib/ui/badges";
import styles from "./ReviewPanel.module.css";

export function ConstraintBadges({
  validation,
  heightChecked,
}: {
  validation: ValidationResult;
  heightChecked?: boolean;
}) {
  return (
    <div>
      <p role="status" className={styles.summary}>
        {summary(validation, heightChecked)}
      </p>
      <ul className={styles.badges}>
        {toBadges(validation, heightChecked).map((b) => (
          <li key={b.code} className={b.ok ? styles.ok : styles.bad}>
            {b.text}
          </li>
        ))}
      </ul>
    </div>
  );
}
