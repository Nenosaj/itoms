type Span = {
  type: "text" | "strong" | "em" | "code" | "link";
  text: string;
  href?: string;
};
type Block = {
  type: "h2" | "h3" | "h4" | "p" | "ul" | "ol" | "pre";
  lines: Span[][];
};

export function safeHref(value: string) {
  if (!/^https?:\/\/[^/]/i.test(value) || /[\x00-\x20\x7f\\]/.test(value))
    return undefined;
  try {
    const url = new URL(value);
    return url.hostname && !url.username && !url.password
      ? url.href
      : undefined;
  } catch {
    return undefined;
  }
}

function inline(text: string): Span[] {
  const result: Span[] = [];
  let cursor = 0;
  for (const match of text.matchAll(
    /`([^`]+)`|\*\*([^*]+)\*\*|\*([^*]+)\*|\[([^\[\]]+)\]\(([^()\s]{1,2048})\)/g,
  )) {
    const index = match.index;
    if (cursor < index)
      result.push({ type: "text", text: text.slice(cursor, index) });
    cursor = index + match[0].length;
    if (match[1]) result.push({ type: "code", text: match[1] });
    else if (match[2]) result.push({ type: "strong", text: match[2] });
    else if (match[3]) result.push({ type: "em", text: match[3] });
    else {
      const href = safeHref(match[5]);
      result.push(
        href
          ? { type: "link", text: match[4], href }
          : { type: "text", text: match[4] },
      );
    }
  }
  if (cursor < text.length)
    result.push({ type: "text", text: text.slice(cursor) });
  return result;
}

// Parse a small Markdown subset into text and allowlisted Vue elements. Raw
// HTML and images never become DOM nodes, and links pass through safeHref.
export function markdown(source: string): Block[] {
  const result: Block[] = [];
  let fenced: string[] | undefined;
  let group: Block | undefined;
  const flushCode = () => {
    if (fenced)
      result.push({
        type: "pre",
        lines: [[{ type: "text", text: fenced.join("\n") }]],
      });
    fenced = undefined;
  };
  for (const line of source.split(/\r?\n/)) {
    if (line.startsWith("```")) {
      if (fenced) flushCode();
      else fenced = [];
      group = undefined;
    } else if (fenced) {
      fenced.push(line);
    } else if (!line.trim()) {
      group = undefined;
    } else {
      const heading = /^(#{1,6})\s+(.+)$/.exec(line);
      const item = /^(?:([-+*])|\d+\.)\s+(.+)$/.exec(line);
      const type = heading
        ? heading[1].length === 1
          ? "h2"
          : heading[1].length === 2
            ? "h3"
            : "h4"
        : item
          ? item[1]
            ? "ul"
            : "ol"
          : "p";
      const spans = inline(heading?.[2] ?? item?.[2] ?? line);
      if (
        group?.type === type &&
        (type === "ul" || type === "ol" || type === "p")
      ) {
        group.lines.push(spans);
      } else {
        group = { type, lines: [spans] };
        result.push(group);
      }
    }
  }
  flushCode();
  return result;
}
