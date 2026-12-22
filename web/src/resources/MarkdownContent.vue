<script lang="ts">
import { defineComponent, h, type VNodeChild } from "vue";
import { markdown } from "./markdown";

export default defineComponent({
  props: { source: { type: String, required: true } },
  setup(props) {
    return () =>
      h(
        "div",
        { class: "knowledge-content" },
        markdown(props.source).map((block) => {
          const lines = block.lines.map((spans) =>
            spans.map((span): VNodeChild => {
              if (span.type === "text") return span.text;
              if (span.type === "link")
                return h(
                  "a",
                  {
                    href: span.href,
                    target: "_blank",
                    rel: "noopener noreferrer",
                    class: "task-link",
                  },
                  span.text,
                );
              return h(span.type, span.text);
            }),
          );
          if (block.type === "ul" || block.type === "ol")
            return h(
              block.type,
              lines.map((line) => h("li", line)),
            );
          if (block.type === "pre") return h("pre", [h("code", lines[0])]);
          return h(
            block.type,
            lines.flatMap((line, index) => (index ? [h("br"), ...line] : line)),
          );
        }),
      );
  },
});
</script>

<style>
@reference "../style.css";
.knowledge-content {
  @apply max-w-[72ch] space-y-4 text-sm leading-relaxed wrap-anywhere;
}
.knowledge-content h2 {
  @apply text-xl font-semibold;
}
.knowledge-content h3 {
  @apply text-lg font-semibold;
}
.knowledge-content h4 {
  @apply font-semibold;
}
.knowledge-content ul {
  @apply list-disc pl-6;
}
.knowledge-content ol {
  @apply list-decimal pl-6;
}
.knowledge-content pre {
  @apply bg-background overflow-x-auto rounded-md p-3;
}
.knowledge-content code {
  @apply bg-background rounded-sm px-1 font-mono text-sm;
}
</style>
