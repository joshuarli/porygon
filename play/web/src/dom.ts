type Child = Node | string | undefined;

interface Attributes {
  class?: string;
  text?: string;
  title?: string;
  data?: Record<string, string>;
}

export function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attributes: Attributes = {},
  children: readonly Child[] = [],
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (attributes.class !== undefined) node.className = attributes.class;
  if (attributes.text !== undefined) node.textContent = attributes.text;
  if (attributes.title !== undefined) node.title = attributes.title;
  for (const [name, value] of Object.entries(attributes.data ?? {})) node.dataset[name] = value;
  node.append(...children.filter(child => child !== undefined));
  return node;
}

export function button(
  attributes: Attributes & {disabled?: boolean},
  children: readonly Child[],
  onClick: () => void,
): HTMLButtonElement {
  const node = element('button', attributes, children);
  node.type = 'button';
  node.disabled = attributes.disabled ?? false;
  node.addEventListener('click', onClick);
  return node;
}

export function byId(id: string): HTMLElement {
  const node = document.getElementById(id);
  if (!node) throw new Error(`The page has no #${id}`);
  return node;
}

export function vector<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attributes: Record<string, string>,
): SVGElementTagNameMap[K] {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  return node;
}
