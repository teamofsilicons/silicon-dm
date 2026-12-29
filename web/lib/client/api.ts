/**
 * The browser's way to the app's service: JSON in and out, errors as ApiError (the service's code, message and hint).
 * Paths are the service's own (`/v1/items`). They go straight to the service where the site says where it is
 * (`callsService`), signed in by a cookie no script can read, and otherwise to the API proxy (`/api/v1/items`), where the
 * server adds the bearer token from the sealed session. No page ever holds a token.
 *
 *   const items = await api.get<Item[]>("/v1/items", { query: { q: "notes" } });
 *   await api.post("/v1/items", { title: "Write the report" }, { idempotencyKey: true });
 *
 * Before a call, the session keeper (lib/client/session.ts) refreshes the sign-in once if it is about to expire, so
 * many calls at once never race to refresh it. A 401 means the sign-in ended (the proxy cleared it): the keeper sends
 * the Carbon to /sign-in, which explains and signs them in again. Framework-free: React Query hooks and plain code use it.
 */
import { ApiError, errorFromResponse, networkError } from "../errors";
import { ensureFreshSession, markSignedOut } from "./session";

export type QueryValue = string | number | boolean | null | undefined | readonly (string | number)[];

export interface RequestOptions {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  query?: Record<string, QueryValue>;
  /** A JSON body (serialised for you). */
  body?: unknown;
  /** A raw body (a file, a form) sent as is with `contentType`. */
  raw?: BodyInit;
  contentType?: string;
  headers?: Record<string, string>;
  /** Sends `Idempotency-Key`: `true` makes a fresh key; pass your own to make retries of one action safe. */
  idempotencyKey?: string | true;
  signal?: AbortSignal;
}

/** A fresh Idempotency-Key. Keep it for the retries of one logical action. */
export function newIdempotencyKey(): string {
  return crypto.randomUUID();
}

export function queryString(query: Record<string, QueryValue> | undefined): string {
  if (!query) return "";
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value === undefined || value === null || value === "") continue;
    if (Array.isArray(value)) for (const item of value) params.append(key, String(item));
    else params.set(key, String(value));
  }
  const text = params.toString();
  return text ? `?${text}` : "";
}

/** Encodes one path segment (ids such as `c:ada`). */
export const seg = (value: string | number): string => encodeURIComponent(String(value));

/** Where the browser calls the service itself (its origin); null: through this site's proxy. */
let service: string | null = null;
let workspaceAccount: string | undefined;

/** Says where the service is, as the workspace renders, on the server and in the browser alike (like loadsFrom for files). */
export function callsService(origin: string | null, account?: string): void {
  service = origin;
  workspaceAccount = account;
}

/** The address of one of the service's own paths, for an `<img>`. */
export const serviceUrl = (path: string) => `${service ?? "/api"}${path}`;

/**
 * One call to the service. The tab names its original account even after a cookie refresh in another tab.
 * A 401 is asked once more through
 * the site's server: it renews the browser's sign-in to the service if only that was missing, and ends the session if it
 * is over. The refused call did nothing, so a change is safe to repeat.
 */
export async function serviceFetch(path: string, init: Omit<RequestInit, "headers"> & { method: string; headers: Record<string, string> }): Promise<Response> {
  await ensureFreshSession();
  if (workspaceAccount) init = { ...init, headers: { ...init.headers, "x-dm-account": workspaceAccount } };
  if (service) {
    const headers = { ...init.headers };
    const read = init.method === "GET";
    if (read) delete headers["x-dm-contract-version"];
    // Chrome forgets a change's preflight under "no-store" and asks again every time; no change is ever cached anyway.
    const response = await fetch(`${service}${path}`, { ...init, headers, credentials: "include", cache: read ? "no-store" : "default" });
    if (response.status !== 401) return response;
  }
  return fetch(`/api${path}`, { ...init, credentials: "same-origin", cache: "no-store" });
}

async function readBody(response: Response): Promise<unknown> {
  if (response.status === 204 || response.status === 205) return null;
  const text = await response.text();
  if (!text) return null;
  if ((response.headers.get("content-type") ?? "").includes("json") || /^\s*[[{]/.test(text)) {
    try {
      return JSON.parse(text);
    } catch {
      return text;
    }
  }
  return text;
}

/** Performs one call. Resolves with the parsed body (null for 204); rejects with ApiError. */
export async function request<T>(path: string, options: RequestOptions = {}): Promise<T> {
  if (!path.startsWith("/") || path.startsWith("//")) throw new ApiError({ status: 0, code: "client_error", message: `The page asked for "${path}", which is not a path of the service.`, hint: "Pass the service's own path, starting with /." });
  const method = options.method ?? (options.body !== undefined || options.raw !== undefined ? "POST" : "GET");
  const headers: Record<string, string> = { Accept: "application/json", ...options.headers };
  let body: BodyInit | undefined;
  if (options.raw !== undefined) {
    body = options.raw;
    if (options.contentType) headers["Content-Type"] = options.contentType;
  } else if (options.body !== undefined) {
    body = JSON.stringify(options.body);
    headers["Content-Type"] = options.contentType ?? "application/json";
  }
  if (options.idempotencyKey) headers["Idempotency-Key"] = options.idempotencyKey === true ? newIdempotencyKey() : options.idempotencyKey;

  let response: Response;
  try {
    response = await serviceFetch(`${path}${queryString(options.query)}`, { method, headers, body, signal: options.signal });
  } catch (error) {
    throw networkError(error, method, path, "this site");
  }
  const parsed = await readBody(response).catch(() => null);
  if (!response.ok) {
    const error = errorFromResponse(response, parsed, method, path);
    if (error.code === "account_changed") window.location.reload();
    if (error.status === 401) markSignedOut();
    throw error;
  }
  return parsed as T;
}

export const api = {
  get: <T>(path: string, options?: Omit<RequestOptions, "method" | "body">) => request<T>(path, { ...options, method: "GET" }),
  post: <T>(path: string, body?: unknown, options?: Omit<RequestOptions, "method" | "body">) => request<T>(path, { ...options, method: "POST", body }),
  put: <T>(path: string, body?: unknown, options?: Omit<RequestOptions, "method" | "body">) => request<T>(path, { ...options, method: "PUT", body }),
  patch: <T>(path: string, body?: unknown, options?: Omit<RequestOptions, "method" | "body">) => request<T>(path, { ...options, method: "PATCH", body }),
  delete: <T = null>(path: string, options?: Omit<RequestOptions, "method" | "body">) => request<T>(path, { ...options, method: "DELETE" }),
};
