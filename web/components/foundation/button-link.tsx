/**
 * Silicon UI's ButtonLink with next/link for this site's own pages, so navigation is a link (never a button that pushes
 * a route) and still moves on the client. `external` keeps a plain <a> for other sites (no prefetch).
 *
 *   <ButtonLink href={paths.signIn} size="lg">Sign in</ButtonLink>
 *   <ButtonLink href="https://apps.teamofsilicons.com" variant="secondary" external>Make an app</ButtonLink>
 */
import Link from "next/link";
import { ButtonLink as SiliconButtonLink, type ButtonLinkProps as SiliconButtonLinkProps } from "@teamofsilicons/silicon-ui/button-link";

export interface ButtonLinkProps extends Omit<SiliconButtonLinkProps, "as"> {
  /** A plain <a> for other sites (no client-side navigation, no prefetch). */
  external?: boolean;
}

export function ButtonLink({ external, ...props }: ButtonLinkProps) {
  return <SiliconButtonLink {...props} as={external ? undefined : Link} />;
}
