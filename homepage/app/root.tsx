import type { ReactNode } from "ardo/react";
import { ArdoActiveLink, useArdoConfig, useArdoPath } from "ardo/runtime";
import {
  MonoArdoErrorBoundary,
  MonoArdoLayout,
  MonoArdoSite,
  type MonoDocsSection,
} from "ferramenta-family/ardo";
import appleTouchIcon from "ferramenta-family/ferra-assets/ferrisma/apple-touch-icon.png?url";
import icon from "ferramenta-family/ferra-assets/ferrisma/favicon.ico?url";
import "ferramenta-family/monografie.css";
import "ferramenta-family/monografie-docs.css";
import "ferramenta-family/monografie-ardo.css";
import "./site.css";
import "./drawings/drawings.css";
import { NAME, PRODUCT, RELEASE, REPOSITORY } from "./ferrisma";

const sections: MonoDocsSection[] = [
  {
    id: "guide",
    label: "Guide",
    to: "/guide/getting-started",
    pages: [
      ["Getting started", "/guide/getting-started"],
      ["How Ferrisma is built", "/how-it-is-built"],
      ["How a port is made", "/how-a-port-is-made"],
      ["Ferrisma vs. Sharp & alternatives", "/vs-sharp"],
      ["Quality calibration", "/quality-calibration"],
      ["Image formats", "/guide/formats"],
      ["Status", "/guide/status"],
      ["Quality gate", "/guide/quality-gate"],
      ["Supported inputs and outputs", "/guide/supported-matrix"],
      ["Architecture", "/guide/architecture"],
      ["Codec architecture", "/guide/codec-architecture"],
      ["Color", "/guide/color"],
      ["Codec development", "/guide/codec-development"],
      ["Release gates", "/guide/release-gates"],
      ["Development", "/guide/development"],
      ["Validation", "/guide/validation"],
    ].map(([label, to]) => ({ label, to })),
  },
  {
    id: "codecs",
    label: "Codecs",
    to: "/codecs/jpeg",
    pages: [
      ["JPEG", "/codecs/jpeg"],
      ["WebP", "/codecs/webp"],
      ["JPEG XL", "/codecs/jpeg-xl"],
      ["AVIF", "/codecs/avif"],
    ].map(([label, to]) => ({ label, to })),
  },
];

/** The header's links: pages, never anchors on the homepage. */
const links = [
  <ArdoActiveLink key="guide" to="/guide/getting-started">
    Guide
  </ArdoActiveLink>,
  <ArdoActiveLink key="built" to="/how-it-is-built">
    How it is built
  </ArdoActiveLink>,
  <ArdoActiveLink key="codecs" to="/codecs/jpeg">
    Codecs
  </ArdoActiveLink>,
  <ArdoActiveLink key="status" to="/guide/status">
    Status
  </ArdoActiveLink>,
];

export function Layout({ children }: { children: ReactNode }) {
  return (
    <MonoArdoLayout icon={icon} appleTouchIcon={appleTouchIcon}>
      {children}
    </MonoArdoLayout>
  );
}

export const ErrorBoundary = MonoArdoErrorBoundary;

const landingPages = new Set([
  "/",
  "/how-it-is-built/",
  "/how-a-port-is-made/",
  "/vs-sharp/",
  "/quality-calibration/",
]);

export default function Root() {
  const path = useArdoPath();
  const { siteUrl } = useArdoConfig();
  // Pages are served as folders, so the canonical spelling ends with a slash.
  const page = path.endsWith("/") ? path : `${path}/`;
  const landing = landingPages.has(page);
  return (
    <>
      {landing && siteUrl && <link rel="canonical" href={new URL(page, siteUrl).href} />}
      <MonoArdoSite
        product={PRODUCT}
        name={NAME}
        release={RELEASE}
        links={links}
        repository={REPOSITORY}
        // The explainers share the homepage's shell; only the homepage has the install chapter.
        start={page === "/" ? { href: "#install" } : undefined}
        sections={landing ? [] : sections}
        // Foundry is the homepage alone; the explainers and the guide stay on paper.
        homeTheme={page === "/" ? "foundry" : "paper"}
        docsClassName={page === "/404/" ? "fx-not-found" : undefined}
        footer={<a href={REPOSITORY}>GitHub</a>}
      />
    </>
  );
}
