# EXP-0N — title (En)

Preregistration template ([PLAN-12 §8](PLAN-12-autonomy-sim-swarm.md)). Copy it, fill every section and commit it before the first run. No results go in this file. Mark every value that is a choice rather than a source with **ASSUMPTION**. After the first run, changes go in a dated "Amendments" section; the original text stays.

Status: written YYYY-MM-DD, before any run.

## Question
One sentence that a run can answer.

## Hypothesis
Direction of the expected difference.

## Null
What holds if the idea does nothing, and the simple baseline that stands for it.

## Arms
Each arm, what differs between them and what is held equal.

## Metrics
Name, formula, unit, primary or secondary. Define every breach or failure counted.

## Held-out set
What is never used to design or tune an arm, and when it is first run.

## Sample size and power
Count per cell and total. The precision or power it gives, with the formula and its assumptions.

## Seeds
Tuning seeds, evaluation seeds, and how arms share them.

## Analysis
Estimator, interval, handling of censored, invalid and failed runs.

## Stop rule
When the experiment stops early, and what result leads to which decision.

## Ethics checklist
Safety limits only; tick each before running.
- [ ] Simulation only; no real aircraft is commanded.
- [ ] Civil, benign tasks: no targeting, pursuit or payload release.
- [ ] No person detection or tracking.

## Compute estimate
Number of runs, and time per run only if measured (state the machine); otherwise "not measured".
