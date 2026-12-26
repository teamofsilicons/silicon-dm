// Checks that fail today for a reason somebody has to fix in DM, by `area: name`. They are printed as KNOWN and do not
// fail the test; one that passes again is named too, so that it is taken out of here.
export const KNOWN = new Set([
  'fields given as lists: speech given as a list',
  'fields given as lists: a GIF given as a list',
]);
