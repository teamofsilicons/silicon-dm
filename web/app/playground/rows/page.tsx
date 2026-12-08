/**
 * /playground/rows: the sidebar's conversation row, four ways side by side, to choose a compact one by looking at them
 * (components/playground/rows-playground.tsx). Made-up conversations; development only (not found in production).
 */
import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { RowsPlayground } from "@/components/playground/rows-playground";

export const metadata: Metadata = { title: "Row playground", robots: { index: false, follow: false } };

export default function RowsPlaygroundPage() {
  if (process.env.NODE_ENV === "production") notFound();
  return <RowsPlayground />;
}
