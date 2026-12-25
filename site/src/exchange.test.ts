// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { chooser } from './chooser';
import { ctrlKey } from './ctrl';
import { exchange } from './exchange';

function mount(enter = false) {
  const sample = exchange('game', { enter });
  const key = ctrlKey();
  document.body.append(sample.element, key);
  const reply = sample.element.querySelector<HTMLButtonElement>('.box button')!;
  const message = sample.element.querySelector<HTMLButtonElement>('.theirs > button')!;
  reply.closest('.box')!.getBoundingClientRect = () => new DOMRect(0, 200, 300, 100);
  message.parentElement!.getBoundingClientRect = () => new DOMRect(0, 20, 300, 100);
  reply.focus();
  return { sample, key, reply, message };
}

function keyboard(type: 'keydown' | 'keyup', stamp: number, init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent(type, { key: 'Control', code: 'ControlLeft', bubbles: true, cancelable: true, ...init });
  Object.defineProperty(event, 'timeStamp', { value: stamp });
  document.activeElement!.dispatchEvent(event);
  expect(event.defaultPrevented).toBe(false);
}

function tap(at: number, init?: KeyboardEventInit) {
  keyboard('keydown', at, init);
  keyboard('keyup', at + 30, init);
}

beforeEach(() => vi.stubGlobal('innerHeight', 844));

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
  vi.restoreAllMocks();
  document.body.replaceChildren();
  window.dispatchEvent(new Event('blur'));
});

describe('Ctrl in the sample', () => {
  it('swaps immediately on the second tap, then restores from Undo', () => {
    const { sample, key } = mount();
    keyboard('keydown', 100);
    expect(key.classList.contains('down')).toBe(true);
    keyboard('keyup', 130);
    expect(key.classList.contains('down')).toBe(false);
    tap(250);
    expect(sample.element.dataset.state).toBe('theirs');
    expect(sample.element.querySelector('.draft')?.textContent).toBe('¿revancha mañana?');
    sample.element.querySelector<HTMLButtonElement>('.undo')!.click();
    expect(sample.element.dataset.state).toBe('own');
    expect(document.querySelectorAll('[role=status]')).toHaveLength(1);
  });

  it('keeps both texts in the box, but only one of them can be read or described', () => {
    const { sample, reply } = mount();
    const [own, foreign] = sample.element.querySelectorAll<HTMLElement>('.words');
    const described = () => document.getElementById(reply.getAttribute('aria-describedby')!);
    expect([own.inert, foreign.inert]).toEqual([false, true]);
    expect(described()).toBe(own);
    reply.click();
    expect([own.inert, foreign.inert]).toEqual([true, false]);
    expect(described()).toBe(foreign);
    expect(foreign.lang).toBe('es');
  });

  it('counts a double-click on the key or the reply as one press', () => {
    const { sample, key, reply } = mount();
    const click = (button: HTMLElement, detail: number) => button.dispatchEvent(new MouseEvent('click', { bubbles: true, detail }));
    for (const [button, state] of [[key, 'theirs'], [reply, 'own']] as const) {
      click(button, 1);
      click(button, 2);
      expect(sample.element.dataset.state).toBe(state);
    }
  });

  it.each(['too slow', 'held', 'Ctrl+C', 'Ctrl+wheel', 'Ctrl+click', 'AltGr'])('ignores %s', (kind) => {
    const { sample, reply } = mount();
    if (kind === 'held') {
      keyboard('keydown', 100);
      keyboard('keyup', 450);
    } else {
      tap(100);
    }
    if (kind === 'Ctrl+C') {
      keyboard('keydown', 150);
      keyboard('keydown', 160, { key: 'c', code: 'KeyC', ctrlKey: true });
      keyboard('keyup', 170);
    }
    if (kind === 'Ctrl+wheel') reply.dispatchEvent(new WheelEvent('wheel', { bubbles: true, ctrlKey: true }));
    if (kind === 'Ctrl+click') reply.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true }));
    if (kind === 'AltGr') {
      keyboard('keydown', 150);
      keyboard('keydown', 152, { key: 'AltGraph', code: 'AltRight', altKey: true });
      keyboard('keyup', 180);
    }
    tap(kind === 'too slow' ? 650 : 500);
    expect(sample.element.dataset.state).toBe('own');
  });

  it('targets the incoming message and shows only one active taxi', () => {
    const { sample, message } = mount();
    document.body.append(exchange('who').element);
    message.focus();
    expect(document.querySelectorAll('[data-ctrl-active] > .taxi')).toHaveLength(1);
    tap(100);
    tap(150);
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(true);
    expect(sample.element.dataset.state).toBe('own');
    tap(250);
    tap(300);
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(false);
  });

  it('lets the pointer target a message, then the on-page key act on it', () => {
    const { sample, message, key } = mount();
    message.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
    key.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
    key.focus();
    key.click();
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(true);
    expect(sample.element.dataset.state).toBe('own');

    // The dock is a button. Physical Ctrl there does not change the story.
    tap(100);
    tap(200);
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(true);
  });

  it('lets physical Ctrl use the indicated target after a mouse move', () => {
    const { sample, key, message } = mount();
    message.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerType: 'mouse' }));
    key.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
    key.focus();
    tap(100);
    tap(200);
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(true);
  });

  it('acts on the reply beside the taxi when the focus is on another button of the sample', () => {
    const { sample } = mount();
    sample.element.querySelector<HTMLButtonElement>('.pick')!.focus();
    tap(100);
    tap(200);
    expect(sample.element.dataset.state).toBe('theirs');
  });

  it('leaves Ctrl alone when the focus is elsewhere, until there is a mouse', () => {
    const { sample } = mount();
    const elsewhere = document.createElement('button');
    document.body.append(elsewhere);
    elsewhere.focus();
    tap(100);
    tap(200);
    expect(sample.element.dataset.state).toBe('own');
    elsewhere.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerType: 'mouse' }));
    tap(1000);
    tap(1100);
    expect(sample.element.dataset.state).toBe('theirs');
  });

  it('leaves Ctrl alone while the list of languages is open, also over a message', () => {
    const { sample, reply } = mount();
    const list = document.createElement('div');
    list.className = 'languages';
    document.body.append(list);
    reply.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerType: 'mouse' }));
    tap(100);
    tap(200);
    expect(sample.element.dataset.state).toBe('own');
    list.remove();
    tap(1000);
    tap(1100);
    expect(sample.element.dataset.state).toBe('theirs');
  });

  it('does not swap a reply that has the focus but is out of sight', () => {
    const { sample, reply } = mount();
    const next = exchange('since');
    document.body.append(next.element);
    reply.closest('.box')!.getBoundingClientRect = () => new DOMRect(0, -400, 300, 100);
    next.element.querySelector('.box')!.getBoundingClientRect = () => new DOMRect(0, 300, 300, 100);
    reply.focus();
    reply.blur();
    reply.focus();
    tap(100);
    tap(200);
    expect(sample.element.dataset.state).toBe('own');
    expect(next.element.dataset.state).toBe('theirs');
  });

  it('uses the visible reply without scrolling', () => {
    const { sample, key, reply } = mount();
    const scroll = vi.spyOn(reply.closest('.box')!, 'scrollIntoView');
    key.click();
    expect(key.hasAttribute('aria-disabled')).toBe(false);
    expect(sample.element.dataset.state).toBe('theirs');
    expect(scroll).not.toHaveBeenCalled();
  });

  it('scrolls to the closest unsent reply and swaps once at scrollend', () => {
    const { sample, key, reply } = mount(true);
    const next = exchange('apps');
    const far = exchange('warning');
    document.body.append(next.element, far.element);
    let top = innerHeight + 100;
    const nextBox = next.element.querySelector<HTMLElement>('.box')!;
    nextBox.getBoundingClientRect = () => new DOMRect(0, top, 300, 100);
    far.element.querySelector<HTMLElement>('.box')!.getBoundingClientRect =
      () => new DOMRect(0, top + 500, 300, 100);
    const scroll = vi.spyOn(nextBox, 'scrollIntoView');
    reply.closest('.box')!.getBoundingClientRect = () => new DOMRect(0, innerHeight + 10, 300, 100);
    sample.element.querySelector<HTMLButtonElement>('.enter')!.click();
    key.focus();
    key.click();
    key.click();
    expect(scroll).toHaveBeenCalledExactlyOnceWith({ block: 'center', behavior: 'smooth' });
    expect(next.element.dataset.state).toBe('own');
    top = 180;
    document.dispatchEvent(new Event('scrollend'));
    document.dispatchEvent(new Event('scrollend'));
    expect(next.element.dataset.state).toBe('theirs');
    expect(key.hasAttribute('aria-busy')).toBe(false);
  });

  it.each([false, true])('finishes without scrollend (reduced motion %s)', (reduced) => {
    vi.useFakeTimers();
    if (reduced) vi.spyOn(window, 'matchMedia').mockReturnValue({ matches: true } as MediaQueryList);
    const { sample, key, reply } = mount();
    const box = reply.closest('.box')!;
    let top = innerHeight + 10;
    box.getBoundingClientRect = () => new DOMRect(0, top, 300, 100);
    const scroll = vi.spyOn(box, 'scrollIntoView').mockImplementation(() => { top = 180; });
    key.click();
    expect(scroll).toHaveBeenCalledWith({ block: 'center', behavior: reduced ? 'instant' : 'smooth' });
    expect(sample.element.dataset.state).toBe('own');
    vi.advanceTimersByTime(reduced ? 0 : 950);
    expect(sample.element.dataset.state).toBe('theirs');
    expect(key.hasAttribute('aria-busy')).toBe(false);
  });
  it('sends only with the sample Enter button and can reset', () => {
    const { sample } = mount(true);
    tap(100);
    tap(200);
    sample.element.querySelector<HTMLButtonElement>('.enter')!.click();
    expect(sample.element.dataset.state).toBe('sent');
    expect(sample.element.querySelector('.draft')?.textContent).toBe('¿revancha mañana?');
    sample.element.querySelector<HTMLButtonElement>('.again')!.click();
    expect(sample.element.dataset.state).toBe('own');
  });
});

it('starts with the translator that was picked before', () => {
  const options = chooser(() => {}, 'chatgpt');
  expect(options.querySelector<HTMLInputElement>('input:checked')?.value).toBe('chatgpt');
  expect(options.querySelectorAll('.translator-sheet:not([inert])')).toHaveLength(1);
  expect(options.querySelector('.translator-sheet:not([inert])')?.textContent).toContain('OpenAI');
});

it('changes the facts and the translated draft when choosing another translator', () => {
  const sample = exchange('who');
  const options = chooser(sample.setTranslator);
  document.body.append(sample.element, options);
  const draft = sample.element.querySelector<HTMLButtonElement>('.box button')!;
  draft.click();
  const chatgpt = options.querySelector<HTMLInputElement>('input[value=chatgpt]')!;
  chatgpt.click();
  expect(options.querySelectorAll('.translator-sheet:not([inert])')).toHaveLength(1);
  expect(options.querySelector('.translator-sheet:not([inert])')?.textContent).toContain('Plus or Pro');
  expect(sample.element.querySelector('.draft')?.textContent).toContain('OpenAI');
});
