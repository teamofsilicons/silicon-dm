/**
 * Every teamofsilicons.com address this site uses, in one place. Pages live on <app>.teamofsilicons.com, and each app's
 * own service on backend.<app>.teamofsilicons.com.
 *
 * The first four are defaults: lib/server/env.ts and lib/server/briefcase.ts read the ones in use when the server starts
 * (SILICON_*_URL), so one build serves any deployment. The rest are links a Carbon opens and pictures pages show.
 */
export const DM_BACKEND_URL = "https://backend.dm.teamofsilicons.com";
export const DM_URL = "https://dm.teamofsilicons.com";
export const ACCOUNTS_BACKEND_URL = "https://backend.accounts.teamofsilicons.com";
export const BRIEFCASE_BACKEND_URL = "https://backend.briefcase.teamofsilicons.com";

/** The pages of the Silicon Accounts at ACCOUNTS_BACKEND_URL. Another Accounts names its own (lib/server/accounts-pages.ts). */
export const ACCOUNTS_URL = "https://accounts.teamofsilicons.com";
export const APPS_URL = "https://apps.teamofsilicons.com";
export const DEVELOPERS_URL = "https://developers.teamofsilicons.com";
export const DOCS_URL = "https://docs.dm.teamofsilicons.com";
/** Serves profile photos. */
export const IRIS_URL = "https://iris.teamofsilicons.com";
