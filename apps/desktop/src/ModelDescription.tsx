import { useState } from "react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import rehypeRaw from "rehype-raw";
import rehypeSanitize, { defaultSchema } from "rehype-sanitize";
import { openModelDescriptionLink } from "./core";
import { errorMessage } from "./modelLabels";

const MAX_DESCRIPTION_CHARACTERS = 256 * 1024;
const descriptionSchema = {
  ...defaultSchema,
  strip: [
    ...(defaultSchema.strip ?? []),
    "style",
    "iframe",
    "object",
    "embed",
    "noscript",
    "svg",
    "math",
    "video",
    "audio",
  ],
};

function descriptionUrl(value: string, baseUrl?: string): string | undefined {
  try {
    const url = new URL(value, baseUrl);
    const host = url.hostname.toLowerCase();
    if (
      url.protocol !== "https:" ||
      url.username ||
      url.password ||
      !host.includes(".") ||
      /^[\d.]+$/.test(host) ||
      host.includes(":") ||
      /(?:^|\.)(?:localhost|local|internal)$/.test(host)
    )
      return undefined;
    return url.href;
  } catch {
    return undefined;
  }
}

function DescriptionImage({
  src,
  alt,
  width,
  height,
}: {
  src: string;
  alt: string;
  width?: number | string;
  height?: number | string;
}) {
  const [failed, setFailed] = useState(false);
  return failed ? (
    <span className="description-image-unavailable">
      Image unavailable: {alt || "model illustration"}
    </span>
  ) : (
    <img
      src={src}
      alt={alt}
      width={width}
      height={height}
      loading="lazy"
      decoding="async"
      referrerPolicy="no-referrer"
      onError={() => setFailed(true)}
    />
  );
}

// Stable renderer identities preserve loaded images and their failure state.
const descriptionComponents: Components = {
  h1: ({ children }) => <h4>{children}</h4>,
  h2: ({ children }) => <h4>{children}</h4>,
  h3: ({ children }) => <h5>{children}</h5>,
  a: ({ href, children }) =>
    href ? (
      <a href={href} rel="noreferrer noopener">
        {children}
      </a>
    ) : (
      <span>{children}</span>
    ),
  img: ({ src, alt, width, height }) =>
    typeof src === "string" && src ? (
      <DescriptionImage
        key={src}
        src={src}
        alt={alt ?? ""}
        width={width}
        height={height}
      />
    ) : (
      <span className="description-image-unavailable">
        Image unavailable: {alt || "unsupported image address"}
      </span>
    ),
  table: ({ children }) => (
    <div className="description-table">
      <table>{children}</table>
    </div>
  ),
};

export default function ModelDescription({
  text,
  html = false,
  baseUrl,
  heading,
}: {
  text: string | null | undefined;
  html?: boolean;
  baseUrl?: string;
  heading?: string;
}) {
  const [error, setError] = useState<string | null>(null);
  const raw = text?.trim() ?? "";
  const readable = html
    ? raw
    : raw.replace(/^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/, "").trim();
  if (!readable) return null;
  return (
    <section
      className="model-description-section"
      aria-label={heading ?? "Model description"}
    >
      {heading && <h3>{heading}</h3>}
      {error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
      {readable.length > MAX_DESCRIPTION_CHARACTERS ? (
        <p className="dependency-error" role="alert">
          This description is too large to preview. Open the source model page
          to read it.
        </p>
      ) : (
        <div
          className="model-description"
          onClick={(event) => {
            const link =
              event.target instanceof Element
                ? event.target.closest("a")
                : null;
            if (!link) return;
            event.preventDefault();
            setError(null);
            void openModelDescriptionLink(link.href).catch((failure: unknown) =>
              setError(errorMessage(failure)),
            );
          }}
        >
          <Markdown
            remarkPlugins={[remarkGfm]}
            rehypePlugins={[rehypeRaw, [rehypeSanitize, descriptionSchema]]}
            urlTransform={(url) => descriptionUrl(url, baseUrl)}
            components={descriptionComponents}
          >
            {readable}
          </Markdown>
        </div>
      )}
    </section>
  );
}
