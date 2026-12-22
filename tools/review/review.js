// Comment widget for reviewing the book. server.py adds it to every page.
//
// Select text in a chapter, type a comment in the box that opens, and press
// Cmd+Enter (or Ctrl+Enter). The widget sends the page, the section, the selected text and
// some text around it to the review server. It also reloads the page when
// `mdbook watch` finishes a new build.
(() => {
  const main = document.querySelector("main");
  if (!main) return;

  const style = document.createElement("style");
  style.textContent = `
    .review-box, .review-toast {
      position: absolute; z-index: 1000; font: 14px system-ui, sans-serif;
      background: #fff; color: #222; border: 1px solid #999; border-radius: 4px;
      box-shadow: 0 2px 8px rgba(0,0,0,.2);
    }
    .review-box { padding: 6px; width: 420px; }
    .review-box blockquote { margin: 0 0 6px; padding: 0 6px; border-left: 3px solid #999;
      max-height: 4em; overflow: hidden; color: #555; font-size: 12px; }
    .review-box textarea { width: 100%; height: 7em; box-sizing: border-box; font: inherit; }
    .review-box .review-hint { font-size: 11px; color: #777; }
    .review-toast { position: fixed; right: 16px; top: 16px; padding: 6px 12px;
      display: flex; align-items: center; gap: 8px; cursor: pointer; }
    .review-spinner { width: 12px; height: 12px; border: 2px solid #ccc;
      border-top-color: #555; border-radius: 50%; animation: review-spin .8s linear infinite; }
    @keyframes review-spin { to { transform: rotate(360deg); } }
  `;
  document.head.appendChild(style);

  let box = null;

  function closeBox() {
    box?.remove();
    box = null;
  }

  // Open the comment box as soon as text in the chapter is selected. A click
  // elsewhere closes an empty box; a box with a draft stays until it is sent
  // or cancelled.
  document.addEventListener("mouseup", (e) => {
    if (box?.contains(e.target)) return;
    // Let the browser settle the selection before reading it.
    setTimeout(() => {
      if (box?.querySelector("textarea").value.trim()) return;
      closeBox();
      const selection = window.getSelection();
      if (selection.isCollapsed || selection.rangeCount === 0) return;
      const range = selection.getRangeAt(0);
      if (!main.contains(range.commonAncestorContainer)) return;
      showBox(range.cloneRange(), range.getBoundingClientRect());
    });
  });

  function showBox(range, rect) {
    const anchor = describe(range);
    box = document.createElement("div");
    box.className = "review-box";
    box.style.left = `${Math.max(8, rect.left + window.scrollX)}px`;
    box.style.top = `${rect.bottom + window.scrollY + 6}px`;
    const quote = document.createElement("blockquote");
    quote.textContent = anchor.quote;
    const text = document.createElement("textarea");
    const hint = document.createElement("div");
    hint.className = "review-hint";
    hint.textContent = "Cmd+Enter to send, Esc to cancel";
    box.append(quote, text, hint);
    document.body.appendChild(box);
    text.focus();

    // Keep mdbook's keyboard shortcuts (arrows change chapter, s searches)
    // away from the text area.
    box.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Escape") {
        closeBox();
      } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
        send({ ...anchor, comment: text.value.trim() });
      }
    });
  }

  // Describes where the selection is, so the source can be found from it.
  function describe(range) {
    const quote = range.toString().trim();
    const block =
      ancestor(range.startContainer, "p, li, td, th, h1, h2, h3, h4, h5, h6, pre, blockquote") ?? main;
    const lead = document.createRange();
    lead.setStart(block, 0);
    lead.setEnd(range.startContainer, range.startOffset);
    const blockText = block.textContent;
    const start = lead.toString().length;
    const end = start + range.toString().length;
    return {
      page: location.pathname,
      section: section(range),
      quote,
      before: blockText.slice(Math.max(0, start - 80), start),
      after: blockText.slice(end, end + 80),
    };
  }

  function ancestor(node, selector) {
    const element = node.nodeType === Node.ELEMENT_NODE ? node : node.parentElement;
    const found = element?.closest(selector);
    return found && main.contains(found) ? found : null;
  }

  // The id and text of the last heading before the selection.
  function section(range) {
    let last = null;
    for (const heading of main.querySelectorAll("h1[id], h2[id], h3[id], h4[id]")) {
      const position = heading.compareDocumentPosition(range.startContainer);
      if (position & Node.DOCUMENT_POSITION_FOLLOWING || heading.contains(range.startContainer)) {
        last = heading;
      }
    }
    return last ? { id: last.id, title: last.textContent.trim() } : null;
  }

  async function send(comment) {
    if (!comment.comment) return;
    try {
      const response = await fetch("/__review/comment", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(comment),
      });
      if (!response.ok) throw new Error(`${response.status} ${response.statusText}`);
      closeBox();
      sent += 1;
      showStatus(
        sent === 1 ? "Comment sent, waiting for a revision" : `${sent} comments sent, waiting for a revision`,
        true,
      );
    } catch (e) {
      showStatus(`Could not send the comment: ${e.message}. Is server.py running?`, false);
      const failed = status;
      setTimeout(() => failed.remove(), 5000);
    }
  }

  // One status message in the top right. While comments wait for a revision
  // it shows a spinner and stays until the page reloads; a comment can be
  // answered without a revision, so a click also dismisses it.
  let status = null;
  let sent = 0;

  function showStatus(message, busy) {
    status?.remove();
    status = document.createElement("div");
    status.className = "review-toast";
    if (busy) {
      const spinner = document.createElement("div");
      spinner.className = "review-spinner";
      status.appendChild(spinner);
    }
    status.append(message);
    status.addEventListener("click", () => {
      status.remove();
      status = null;
      sent = 0;
    });
    document.body.appendChild(status);
  }

  // Reload when a new build is ready, unless a comment is being written.
  let version = null;
  setInterval(async () => {
    try {
      const current = await (await fetch("/__review/version")).text();
      if (version === null) version = current;
      else if (current !== version && !box) location.reload();
    } catch {
      // The server is restarting or a build is in progress; try again.
    }
  }, 1000);
})();
