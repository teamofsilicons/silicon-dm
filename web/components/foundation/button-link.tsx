/**
 * Silicon UI's ButtonLink for this site's own pages: navigation goes through a link, never a button with a router push.
 * It renders next/link, so a move inside the site stays on the client; the same variants and sizes as <Button>, and the
 * same squircle.
 *
 *   <ButtonLink href={paths.signIn} size="lg">Sign in</ButtonLink>
 *   <ButtonLink href="https://apps.teamofsilicons.com" variant="secondary" external>Make an app</ButtonLink>
 */
import Link from "next/link";
import { ButtonLink as SiliconButtonLink, type ButtonLinkProps as SiliconButtonLinkProps } from "@teamofsilicons/silicon-ui/button-link";

export interface ButtonLinkProps extends Omit<SiliconButtonLinkProps, "as"> {
  /** A plain <a> for other sites (no client-side navigation, no prefetch). */
  external?: boolean;
  /** Next's link prefetching (rows of links turn it off). */
  prefetch?: boolean;
}

export function ButtonLink({ external, prefetch, ...props }: ButtonLinkProps) {
  if (external) return <SiliconButtonLink {...props} data-sq="surface" />;
  // ButtonLink hands every prop it does not know to the element it renders: here, next/link's own prefetch.
  const link = { ...props, prefetch };
  return <SiliconButtonLink {...link} as={Link} data-sq="surface" />;
}
