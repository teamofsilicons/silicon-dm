/**
 * /playground/sidebar: three ways DM's sidebar could sit on Silicon UI's AppShell, to choose by using them
 * (components/playground/sidebar-playground.tsx). Made-up conversations; development only (not found in production).
 */
import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { SidebarPlayground } from "@/components/playground/sidebar-playground";

export const metadata: Metadata = { title: "Sidebar playground", robots: { index: false, follow: false } };

export default function SidebarPlaygroundPage() {
  if (process.env.NODE_ENV === "production") notFound();
  return <SidebarPlayground />;
}
