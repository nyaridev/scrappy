// Overlay: a Download button in a top corner of the video under the pointer, on every site and in every frame, when
// that video is at least 200 by 120 pixels and has no button of the site's own (ADR-0035, ADR-0049). It sends the video's
// own page where the site has one, else the video's file when it has a web link; any other goes as `null`, for the
// background script to pick the page or what the tab loaded.

import { postLink, postOf } from "../sites/posts";
import { makeButton, type PageButton, type Target } from "./button";

// ── Constants ─────────────────────────────
const MIN_WIDTH = 200;
const MIN_HEIGHT = 120;
const INSET = 10;
/** Further down than a player's own row of buttons at its top. */
const BELOW = 56;
const CONTROLS = "a, button, input, [role='button']";
/** How long the button stays after the pointer leaves the video, so it can be reached. */
const LINGER_MS = 600;

// ── Private helpers ───────────────────────
/** What's inside a web component, also a closed one: only an extension may ask for that. */
function shadowOf(element: Element): ShadowRoot | null {
  if (!(element instanceof HTMLElement)) return null;
  return (browser.dom?.openOrClosedShadowRoot(element) as ShadowRoot | null | undefined) ?? element.shadowRoot;
}

/** The videos of `root` and of the web components at this point. Players lay their controls over the video, so the
 * element under the pointer is rarely the video itself. */
function videosAt(x: number, y: number, root: Document | ShadowRoot, seen: Set<Node>): HTMLVideoElement[] {
  if (seen.has(root)) return [];
  seen.add(root);
  const inside = root.elementsFromPoint(x, y).flatMap((element) => {
    const shadow = shadowOf(element);
    return shadow ? videosAt(x, y, shadow, seen) : [];
  });
  return [...inside, ...root.querySelectorAll("video")];
}

/** Where `element` shows. The page itself, for an embedded player, is all of its frame: YouTube keeps the video out of
 * sight until it plays. */
function boxOf(element: Element): DOMRect {
  if (element === document.documentElement) return new DOMRect(0, 0, window.innerWidth, window.innerHeight);
  return element.getBoundingClientRect();
}

function isUnder(element: Element, x: number, y: number): boolean {
  const box = boxOf(element);
  const big = box.width >= MIN_WIDTH && box.height >= MIN_HEIGHT;
  return big && x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;
}

function elementAt(x: number, y: number): Element | undefined {
  const isPlayer = window !== window.top && postLink(location.href);
  const elements = isPlayer ? [document.documentElement] : videosAt(x, y, document, new Set());
  return elements.find((one) => isUnder(one, x, y));
}

/** Whether one of the page's own controls is at this place. A link around the whole video isn't one. */
function isTaken(place: DOMRect, video: DOMRect, own: HTMLElement): boolean {
  const y = place.top + place.height / 2;
  return [place.left, place.left + place.width / 2, place.right - 1].some((x) =>
    document.elementsFromPoint(x, y).some((element) => {
      const box = element === own ? null : element.closest(CONTROLS)?.getBoundingClientRect();
      return !!box && box.width * box.height < (video.width * video.height) / 4;
    }),
  );
}

/** What the button on `element` sends; `null` when it can't be told which of the site's posts it is. */
function targetOf(element: Element): Target | null {
  const post = postOf(element);
  if (post && post !== "several") return { url: post, title: null };
  const source = element instanceof HTMLVideoElement ? element.currentSrc : "";
  if (/^https?:/.test(source)) return { url: source, title: document.title || null };
  return post ? null : { url: null, title: document.title || null };
}

// ── Public API ────────────────────────────
/** Starts showing the overlay button over videos, but not where `hasOwn` says the site's own button sends that link. */
export function watchVideos(hasOwn: (url: string) => boolean) {
  let button: PageButton | null = null;
  let over: Element | null = null;
  /** What the target was read from: players put the next video in the same element. */
  let read = "";
  let target: Target | null = null;
  let hide = 0;
  let frame = 0;

  /** The button, made once a video needs it: most frames never do. */
  function shown(aimed: Target): PageButton {
    if (!button) {
      button = makeButton("overlay", true, aimed);
      button.host.style.cssText = "position:fixed;z-index:2147483647;display:none;";
      document.documentElement.append(button.host);
    }
    button.aim(aimed);
    return button;
  }

  /** Puts the button in the video's right corner, else its left one, else lower, wherever the page has no control. */
  function place(element: Element, host: HTMLElement) {
    const box = boxOf(element);
    const [width, height] = [host.offsetWidth, host.offsetHeight];
    const top = Math.max(box.top, 0) + INSET;
    const right = Math.min(box.right, window.innerWidth) - width - INSET;
    const spots = [
      [right, top],
      [Math.max(box.left, 0) + INSET, top],
      [right, top + BELOW],
    ].map(([left, y]) => new DOMRect(left, y, width, height));
    const spot = spots.find((one) => !isTaken(one, box, host)) ?? spots[0];
    host.style.top = `${spot?.top}px`;
    host.style.left = `${spot?.left}px`;
  }

  function show(on: boolean) {
    if (button) button.host.style.display = on ? "inline-flex" : "none";
  }

  function leave() {
    show(false);
    over = null;
  }

  function follow(x: number, y: number) {
    const element = elementAt(x, y);
    if (!element) {
      if (!over || button?.host.matches(":hover")) return;
      clearTimeout(hide);
      hide = window.setTimeout(leave, LINGER_MS);
      return;
    }
    clearTimeout(hide);
    const now = `${location.href} ${element instanceof HTMLVideoElement ? element.currentSrc : ""}`;
    if (element !== over || now !== read) {
      [over, read, target] = [element, now, targetOf(element)];
    }
    if (!target || (target.url && hasOwn(target.url))) return show(false);
    const { host } = shown(target);
    show(true);
    place(element, host);
  }

  const onPointer = (event: PointerEvent) => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => follow(event.clientX, event.clientY));
  };
  document.addEventListener("pointermove", onPointer, { passive: true });
  document.addEventListener("scroll", () => over && button && place(over, button.host), {
    passive: true,
    capture: true,
  });
  // Out of a frame, the pointer's moves aren't heard any more.
  document.documentElement.addEventListener("pointerleave", () => {
    clearTimeout(hide);
    hide = window.setTimeout(leave, LINGER_MS);
  });
}
