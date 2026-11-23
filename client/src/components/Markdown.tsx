import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";

/** Renders PRD markdown with GFM tables/lists and the `.prose-prd` styles. */
export function Markdown({ content, className }: { content: string; className?: string }) {
  return (
    <div className={className ?? "prose-prd"}>
      <ReactMarkdown remarkPlugins={[remarkGfm]}>{content}</ReactMarkdown>
    </div>
  );
}
