import { h, icon } from './dom';
import { t } from './i18n';

interface Target {
  element: HTMLElement;
  toggle: () => void;
}

const targets = new WeakMap<Element, Target>();
let shown: Target | undefined;
let overKey = false;
/** Somebody who uses a mouse sees the taxi, so the keys act on what it stands beside, wherever the focus was
 * left. Without one, Ctrl may only be there to silence a screen reader. Then it needs the focus in a sample. */
let hasMouse = false;
let pointed: Target | undefined;
let last: Target | undefined;
let pressed: { target: Target; at: number; code: string } | undefined;
let tapped: typeof pressed;
let frame = 0;
let started = false;
let arriving: HTMLButtonElement | undefined;
const tapLimit = 300;
const gapLimit = 500;

function targetOf(element: EventTarget | null) {
  return element instanceof Element
    ? targets.get(element.closest('[data-ctrl-target]:not([data-sent])')!)
    : undefined;
}

function connected(target: Target | undefined) {
  return target?.element.isConnected && !target.element.hasAttribute('data-sent') ? target : undefined;
}

/** What they point at, or else what has the focus, unless they scrolled away from it. */
function scopedTarget() {
  const focused = targetOf(document.activeElement);
  return connected(pointed) ?? (focused && visible(replyBox(focused.element).getBoundingClientRect()) ? focused : undefined);
}

/** What the keys of the keyboard act on. */
function keyTarget() {
  // The open list of languages comes first.
  if (document.querySelector('.languages')) return undefined;
  const inSample = !!document.activeElement?.closest('.exchange');
  return scopedTarget() ?? (inSample || hasMouse ? connected(shown) : undefined);
}

function replyBox(element: HTMLElement) {
  return element.querySelector<HTMLElement>('.box') ?? element;
}

function visible({ top, bottom }: DOMRect, whole = false) {
  const bar = document.querySelector<HTMLElement>('.bar')?.getBoundingClientRect();
  const bottomEdge = bar && bar.width > innerWidth / 2 ? bar.top : innerHeight;
  const header = document.querySelector('header');
  const topEdge = header && getComputedStyle(header).position === 'sticky' ? header.getBoundingClientRect().bottom : 0;
  const visibleHeight = Math.min(bottom, bottomEdge) - Math.max(top, topEdge);
  // A reply that is higher than the screen can't be seen whole.
  const enough = whole ? Math.min(bottom - top, bottomEdge - topEdge) - 1 : Math.min(44, (bottom - top) / 2);
  return visibleHeight > 0 && visibleHeight >= enough;
}

function nearest(inSight = true) {
  let closest: Target | undefined;
  let distance = Infinity;
  for (const element of document.querySelectorAll<HTMLElement>('.mine[data-ctrl-target]:not([data-sent])')) {
    const box = replyBox(element).getBoundingClientRect();
    if (inSight && !visible(box)) continue;
    const { top, bottom } = box;
    const next = Math.abs((top + bottom) / 2 - innerHeight / 2);
    if (next < distance) {
      distance = next;
      closest = targets.get(element);
    }
  }
  return closest;
}

function paintKey() {
  const key = document.querySelector<HTMLButtonElement>('.ctrl-key');
  if (!key) return;
  key.classList.toggle('down', !!pressed);
}

function show(target: Target | undefined) {
  if (shown !== target) {
    shown?.element.removeAttribute('data-ctrl-active');
    shown = target;
    shown?.element.setAttribute('data-ctrl-active', '');
  }
  paintKey();
}

function refresh() {
  const scope = scopedTarget();
  const atKey = overKey || document.activeElement?.matches('.ctrl-key');
  show((atKey ? connected(last) : scope) ?? nearest());
  if (!connected(last)) last = undefined;
}

function schedule() {
  if (frame) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    refresh();
  });
}

function cancel() {
  pressed = tapped = undefined;
  paintKey();
}

function hasOtherModifier(event: KeyboardEvent) {
  return event.altKey || event.metaKey || event.shiftKey || event.getModifierState('AltGraph');
}

function listen() {
  if (started) return;
  started = true;
  document.addEventListener('keydown', (event) => {
    if (event.key !== 'Control' || event.repeat || pressed || hasOtherModifier(event)) {
      cancel();
      return;
    }
    const target = keyTarget();
    if (!target) return cancel();
    pressed = { target, at: event.timeStamp, code: event.code };
    paintKey();
  }, true);
  document.addEventListener('keyup', (event) => {
    if (event.key !== 'Control' || hasOtherModifier(event)) return cancel();
    const held = pressed;
    pressed = undefined;
    paintKey();
    if (!held || held.target !== keyTarget() || held.code !== event.code ||
      event.timeStamp - held.at > tapLimit) return cancel();
    if (tapped?.target === held.target && tapped.code === held.code && held.at - tapped.at <= gapLimit) {
      tapped = undefined;
      held.target.toggle();
    } else {
      tapped = { ...held, at: event.timeStamp };
    }
  }, true);

  function point(event: PointerEvent) {
    if (event.pointerType === 'touch') return;
    if (event.type === 'pointermove' && event.pointerType === 'mouse') hasMouse = true;
    const target = targetOf(event.target);
    const onKey = event.target instanceof Element && !!event.target.closest('.ctrl-key');
    if (target === pointed && onKey === overKey) return;
    if (target !== pointed) cancel();
    pointed = target;
    if (target) last = target;
    overKey = onKey;
    refresh();
  }
  document.addEventListener('pointerover', point);
  document.addEventListener('pointermove', point);
  document.addEventListener('pointerout', (event) => {
    if (!event.relatedTarget) {
      pointed = undefined;
      overKey = false;
      cancel();
      refresh();
    }
  });
  document.addEventListener('focusin', (event) => {
    cancel();
    const target = targetOf(event.target);
    if (target) {
      pointed = undefined;
      last = target;
    }
    refresh();
  });
  document.addEventListener('focusout', () => { cancel(); schedule(); });
  for (const name of ['pointerdown', 'click', 'wheel', 'contextmenu']) {
    document.addEventListener(name, cancel, { capture: true, passive: true });
  }
  window.addEventListener('blur', () => {
    hasMouse = overKey = false;
    pointed = last = undefined;
    cancel();
    refresh();
  });
  window.addEventListener('scroll', () => { pointed = last = undefined; cancel(); schedule(); }, { passive: true });
  window.addEventListener('resize', schedule);
}

export function ctrlTarget(element: HTMLElement, toggle: () => void) {
  element.setAttribute('data-ctrl-target', '');
  targets.set(element, { element, toggle });
  listen();
  schedule();
}

function useKey(key: HTMLButtonElement) {
  if (arriving?.isConnected) return;
  const active = connected(shown);
  const target = active && visible(replyBox(active.element).getBoundingClientRect()) ? active : nearest() ?? nearest(false);
  if (!target) return;
  const box = replyBox(target.element);
  if (visible(box.getBoundingClientRect(), true)) {
    show(target);
    target.toggle();
    return;
  }

  cancel();
  arriving = key;
  key.setAttribute('aria-busy', 'true');
  const finish = () => {
    clearTimeout(deadline);
    document.removeEventListener('scrollend', onArrival);
    key.removeAttribute('aria-busy');
    if (arriving === key) arriving = undefined;
    if (!key.isConnected || !connected(target)) return;
    if (!visible(box.getBoundingClientRect())) box.scrollIntoView({ block: 'center', behavior: 'instant' });
    show(target);
    target.toggle();
  };
  const onArrival = () => {
    if (visible(box.getBoundingClientRect(), true)) finish();
  };
  const instant = matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Some browsers have no scrollend, and even those that do don't fire it if the scroll position didn't change.
  const deadline = window.setTimeout(finish, instant ? 0 : 950);
  document.addEventListener('scrollend', onArrival);
  box.scrollIntoView({ block: 'center', behavior: instant ? 'instant' : 'smooth' });
}

export function ctrlKey() {
  listen();
  schedule();
  const key = h('button', {
    class: 'ctrl ctrl-key',
    onclick: sampleClick(() => useKey(key)),
  }, t('app.key'), icon('tap'));
  return key;
}

export function sampleClick(action: () => void) {
  return (event: MouseEvent) => {
    // The second click of a double-click would only undo the first one.
    if (event.detail < 2 && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) action();
  };
}
