import {byId} from './dom';

export type Explanation = () => Node[];

const GAP = 8;

const explanations = new WeakMap<Element, Explanation>();
let anchor: Element | undefined;
let described: Element | undefined;

/** Shows what `build` returns while the pointer or the keyboard focus is on `node`. */
export function explain<T extends HTMLElement>(node: T, build: Explanation): T {
  explanations.set(node, build);
  return node;
}

/** Like `explain`, for a node the keyboard could not reach otherwise. */
export function explainAlone<T extends HTMLElement>(node: T, build: Explanation): T {
  node.tabIndex = 0;
  return explain(node, build);
}

function explainedNode(target: EventTarget | null): Element | undefined {
  let node = target instanceof Element ? target : null;
  while (node && !explanations.has(node)) node = node.parentElement;
  return node ?? undefined;
}

function show(next: Element | undefined): void {
  if (next === anchor) return;
  hideTooltip();
  anchor = next;
  refreshTooltip();
}

export function hideTooltip(): void {
  described?.removeAttribute('aria-describedby');
  anchor = described = undefined;
  byId('details').hidden = true;
}

/** Brings the open tooltip up to date, or closes it when its node has left the page. */
export function refreshTooltip(): void {
  const build = anchor && explanations.get(anchor);
  if (!anchor?.isConnected || !build) {
    hideTooltip();
    return;
  }
  const panel = byId('details');
  panel.replaceChildren(...build());
  panel.hidden = false;
  described = anchor.querySelector('button') ?? anchor;
  described.setAttribute('aria-describedby', 'details');
  place(panel, anchor.getBoundingClientRect());
}

function place(panel: HTMLElement, around: DOMRect): void {
  const {width, height} = panel.getBoundingClientRect();
  const [right, bottom] = [window.innerWidth - width - GAP, window.innerHeight - height - GAP];
  const across = Math.max(GAP, Math.min(around.left, right));
  const down = Math.max(GAP, Math.min(around.top, bottom));
  const places = [
    {left: across, top: around.top - height - GAP},
    {left: across, top: around.bottom + GAP},
    {left: around.right + GAP, top: down},
    {left: around.left - width - GAP, top: down},
  ];
  const fits = places.find(({left, top}) => left >= GAP && left <= right && top >= GAP && top <= bottom);
  const {left, top} = fits ?? {left: across, top: GAP};
  panel.style.setProperty('left', `${left}px`);
  panel.style.setProperty('top', `${top}px`);
}

export function followPointerAndFocus(): void {
  document.addEventListener('pointerover', ({target}) => show(explainedNode(target)));
  document.documentElement.addEventListener('pointerleave', ({pointerType}) => {
    if (pointerType === 'mouse') hideTooltip();
  });
  document.addEventListener('focusin', ({target}) => {
    if (target instanceof Element && target.matches(':focus-visible')) show(explainedNode(target));
  });
  document.addEventListener('focusout', hideTooltip);
  document.addEventListener('keydown', ({key}) => {
    if (key === 'Escape') hideTooltip();
  });
}
