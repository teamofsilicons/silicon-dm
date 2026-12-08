/**
 * Allo (Josh Puckett, SIL OFL 1.1, assets/fonts/allo with its licence), the face of every Silicon product: the variable
 * font, weight 100 to 900, with a roundness axis Silicon UI sets to 20 (--font-roundness). Silicon UI's --font-body and
 * --font-display read --font-allo, which this puts on <html> (app/layout.tsx). Self-hosted by next/font, so the CSP
 * keeps font-src 'self', and preloaded, so text never paints in a fallback first. The same file as the Apps store's.
 */
import localFont from "next/font/local";

const allo = localFont({
  src: [{ path: "../assets/fonts/allo/AlloVariable.woff2", weight: "100 900", style: "normal" }],
  variable: "--font-allo",
  display: "swap",
  fallback: ["system-ui", "sans-serif"],
});

/** The class name that puts Allo's variable on <html>. */
export const siteFontVariable = allo.variable;
