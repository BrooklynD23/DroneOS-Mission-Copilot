/* tslint:disable */
/* eslint-disable */

/**
 * `ObstacleInput` JSON in, a JSON array of `ObstacleViolation` out.
 */
export function checkObstacles(input_json: string): string;

export function compileMission(input_json: string): string;

export function engineVersion(): string;

/**
 * An approved mission as a file: `format` is `"qgc"` (`.plan`) or `"kmz"`.
 * Input is `export::ExportInput` JSON.
 */
export function exportMission(input_json: string, format: string): Uint8Array;

export function validateMission(input_json: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly checkObstacles: (a: number, b: number) => [number, number, number, number];
    readonly compileMission: (a: number, b: number) => [number, number, number, number];
    readonly engineVersion: () => [number, number];
    readonly exportMission: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly validateMission: (a: number, b: number) => [number, number, number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
