import DOMPurify from "dompurify";

export interface LinkClassification {
  readonly kind: "anchor" | "local" | "external" | "blocked";
  readonly href: string;
  readonly reason?: string;
}

export interface ImageClassification {
  readonly allowed: boolean;
  readonly isRemote: boolean;
  readonly isSvg: boolean;
  readonly normalizedSrc: string;
  readonly blockedReason?: string;
}

const SAFE_RASTER_DATA_URI =
  /^data:image\/(png|jpeg|jpg|webp|gif);base64,[a-z0-9+/=]+$/i;

function hasUnsafeScheme(value: string): boolean {
  const compact = value.replace(/[\u0000-\u0020]+/g, "").toLowerCase();
  return (
    compact.startsWith("javascript:") ||
    compact.startsWith("vbscript:") ||
    compact.startsWith("data:") ||
    compact.startsWith("file:")
  );
}

/**
 * Validates Markdown link targets and blocks executable or unsafe URI schemes.
 */
export function classifyAndValidateLink(rawHref: string): LinkClassification {
  const trimmed = rawHref.trim();
  if (!trimmed || trimmed.includes("\u0000")) {
    return { kind: "blocked", href: "", reason: "Empty or malformed link URL" };
  }

  if (trimmed.startsWith("#")) {
    return { kind: "anchor", href: trimmed };
  }

  if (SAFE_RASTER_DATA_URI.test(trimmed)) {
    return { kind: "blocked", href: "", reason: "Data URI links are disabled" };
  }

  if (hasUnsafeScheme(trimmed)) {
    return {
      kind: "blocked",
      href: "",
      reason: "Blocked unsafe URI protocol",
    };
  }

  if (/^https?:\/\//i.test(trimmed) || /^mailto:/i.test(trimmed)) {
    return { kind: "external", href: trimmed };
  }

  if (/^[a-z][a-z0-9+.-]*:/i.test(trimmed)) {
    return {
      kind: "blocked",
      href: "",
      reason: "Unsupported external link scheme",
    };
  }

  return { kind: "local", href: trimmed };
}

/**
 * Validates Markdown image sources, disabling remote images by default for untrusted content.
 */
export function classifyImageSource(
  rawSrc: string,
  allowRemoteImages: boolean,
): ImageClassification {
  const trimmed = rawSrc.trim();
  if (!trimmed || trimmed.includes("\u0000")) {
    return {
      allowed: false,
      isRemote: false,
      isSvg: false,
      normalizedSrc: "",
      blockedReason: "Empty or invalid image path",
    };
  }

  const isSvg = /\.svg(\?.*|#.*)?$/i.test(trimmed);

  if (SAFE_RASTER_DATA_URI.test(trimmed)) {
    return {
      allowed: true,
      isRemote: false,
      isSvg: false,
      normalizedSrc: trimmed,
    };
  }

  if (/^https?:\/\//i.test(trimmed)) {
    if (!allowRemoteImages) {
      return {
        allowed: false,
        isRemote: true,
        isSvg,
        normalizedSrc: trimmed,
        blockedReason: "Remote images are disabled for untrusted documents",
      };
    }
    return {
      allowed: true,
      isRemote: true,
      isSvg,
      normalizedSrc: trimmed,
    };
  }

  if (hasUnsafeScheme(trimmed) || /^[a-z][a-z0-9+.-]*:/i.test(trimmed)) {
    return {
      allowed: false,
      isRemote: false,
      isSvg,
      normalizedSrc: "",
      blockedReason: "Blocked unsafe image URI scheme",
    };
  }

  if (trimmed.startsWith("//") || trimmed.startsWith("\\\\")) {
    return {
      allowed: false,
      isRemote: true,
      isSvg,
      normalizedSrc: "",
      blockedReason: "Blocked network UNC/protocol-relative image path",
    };
  }

  return {
    allowed: true,
    isRemote: false,
    isSvg,
    normalizedSrc: trimmed,
  };
}

const FORBID_TAGS = [
  "script",
  "style",
  "iframe",
  "object",
  "embed",
  "applet",
  "form",
  "textarea",
  "select",
  "button",
  "meta",
  "link",
  "base",
  "svg",
  "math",
];

const FORBID_ATTR = [
  "onerror",
  "onload",
  "onclick",
  "onmouseover",
  "onfocus",
  "onblur",
  "onchange",
  "onsubmit",
  "style",
  "formaction",
  "srcdoc",
];

/**
 * Defense-in-depth sanitizer used in Node unit tests (where DOMPurify lacks a global DOM)
 * and paired with DOMPurify in browser/WebView2 runtime.
 */
export function stripUnsafeHtmlFallback(html: string): string {
  return html
    .replace(
      /<(script|style|iframe|object|embed|applet|form|textarea|select|button)\b[^>]*>[\s\S]*?<\/\1>/gi,
      "",
    )
    .replace(
      /<(script|style|iframe|object|embed|applet|form|meta|link|base)\b[^>]*\/?>/gi,
      "",
    )
    .replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, "")
    .replace(
      /\s(href|src|xlink:href|formaction)\s*=\s*(?:"\s*(?:javascript|vbscript|data:text\/html)[^"]*"|'\s*(?:javascript|vbscript|data:text\/html)[^']*')/gi,
      "",
    );
}

/**
 * Sanitizes transformed Markdown HTML using DOMPurify in browser environments.
 */
export function sanitizeMarkdownHtml(rawHtml: string): string {
  const preCleaned = stripUnsafeHtmlFallback(rawHtml);

  if (
    typeof window !== "undefined" &&
    typeof DOMPurify?.sanitize === "function"
  ) {
    return DOMPurify.sanitize(preCleaned, {
      FORBID_TAGS,
      FORBID_ATTR,
      ALLOW_DATA_ATTR: true,
      ALLOWED_URI_REGEXP:
        /^(?:(?:https?|mailto|asset):|[^a-z]|[a-z+.-]+(?:[^a-z+.-:]|$))/i,
    });
  }

  return preCleaned;
}

/**
 * Sanitizes rendered SVG markup (from Mermaid or local SVG assets).
 */
export function sanitizeSvgMarkup(rawSvg: string): string {
  const stripped = rawSvg
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, "")
    .replace(/<foreignObject\b[^>]*>[\s\S]*?<\/foreignObject>/gi, "")
    .replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, "")
    .replace(
      /\s(?:href|xlink:href)\s*=\s*(?:"\s*(?:javascript|vbscript|data:text\/html)[^"]*"|'\s*(?:javascript|vbscript|data:text\/html)[^']*')/gi,
      "",
    );

  if (
    typeof window !== "undefined" &&
    typeof DOMPurify?.sanitize === "function"
  ) {
    return DOMPurify.sanitize(stripped, {
      USE_PROFILES: { svg: true, svgFilters: true },
      FORBID_TAGS: ["script", "foreignObject", "iframe", "object", "embed"],
      FORBID_ATTR,
    });
  }

  return stripped;
}
