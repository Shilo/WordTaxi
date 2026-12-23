import { useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { createEditor, Node, type BaseEditor, type Descendant } from 'slate';
import { Editable, Slate, withReact, type ReactEditor } from 'slate-react';

type Message = { author?: string; reply?: string; picture?: boolean; text: React.ReactNode };

/** Makes screen readers pause. */
const pause = <span className="hidden">,</span>;

const chats: Record<string, Message[]> = {
  Mateo: [
    { author: 'Mateo', text: 'jajaja no mames wey, esa pelea estuvo brutal' },
    {
      text: (
        <>
          oye <span role="button">@Yuki</span> ¿la <em>repetimos</em> <strong>mañana</strong>?{'\n'}trae a <a href="https://example.com/x">https://example.com/x</a>
          <img alt=":wave:" width="16" height="16" src="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'/>" />
          <span> <time aria-label="Today at 10:05"><span>(edited)</span></time></span>
        </>
      ),
    },
    {
      text: (
        <>
          <blockquote>una cita</blockquote>
          <ul><li>uno</li><li>dos</li></ul>
        </>
      ),
    },
    { author: 'Yuki', reply: 'oye Yuki', text: '草 それはやばいw' },
    { author: 'Mateo', text: null, picture: true },
  ],
  Sam: [{ author: 'Sam', text: 'yo you on tonight?' }],
  // Every kind of text that Discord has, with its own elements.
  Ana: [
    {
      text: (
        <>
          hola <strong>muy <em>importante</em></strong> y <u>subrayado <strong>ya</strong></u> o <s>no</s>, usa <code className="inline">/ayuda</code> 2*3*4{'\n'}una línea que es tan larga que lo que sigue ya no cabe <a href="https://example.com/x"><span>aquí, en la línea siguiente</span></a>{'\n\n'}   fin
          <span> <time aria-label="Today at 10:05"><span>(edited)</span></time></span>
        </>
      ),
    },
    {
      text: (
        <>
          <h2><span>Reglas </span><strong>nuevas</strong>{pause}</h2>
          <ul>
            <li><span>uno</span>{pause}</li>
            <li><span>dos</span>{pause}<ul><li><span>y medio</span>{pause}</li></ul></li>
          </ul>
          <ol start={9}><li><span>nueve</span>{pause}</li><li><span>diez</span>{pause}</li></ol>
          <small><span>letra pequeña</span></small>
        </>
      ),
    },
    {
      text: (
        <>
          <span>mira:</span>
          <pre>
            <code className="hljs"><span>fn</span> main() {'{'}{'\n\n'}{'}'}</code>
            <button aria-label="Copy" />
          </pre>
          <div className="quote"><div /><blockquote><span>primera{'\n\n'}tercera </span><strong>ya</strong></blockquote></div>
          <span>fin</span>
        </>
      ),
    },
  ],
  // What other apps on the web are like.
  Web: [],
};

const web = (
  <ul className="web" aria-label="Messages">
    {['uno', 'dos'].map((name) => (
      <li key={name}>
        <button>Mateo</button>
        <div>
          <div>{`hola ${name}, `}<b>muy</b> <i>bien</i></div>
          <div>{`otra ${name}, `}<del>cosa</del> <img alt="👋" width="16" height="16" src="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'/>" /> <a href="https://example.com/y">aquí</a><br />y <span className="mono">x = 1</span></div>
        </div>
        <span>10:05</span>
      </li>
    ))}
    <li>directo <b>en</b> la fila a las 10:30</li>
    <li>
      <blockquote><a href="https://example.com/z">Mateo: ¿vienes?</a></blockquote>
      <div>claro que <b>sí</b></div>
    </li>
    <li>
      <div>
        <div><b>Aviso</b></div>
        <div>{'mañana a las '}<b>10:30</b>{' cuesta 9.50'}</div>
        <ul><li>primero</li><li>segundo <b>ya</b></li></ul>
      </div>
      <span>10:06</span>
    </li>
    <li><div><blockquote>¿comemos?</blockquote><div>vale</div><div>a las dos</div></div></li>
    <li><ul><li>solo</li><li>esto<br />más</li></ul></li>
  </ul>
);

const empty: Descendant[] = [{ type: 'line', children: [{ text: '' }] } as Descendant];

function App() {
  const [chat, setChat] = useState('Mateo');
  const [sent, setSent] = useState<string[]>([]);
  const [drafts] = useState<Record<string, ReactEditor & BaseEditor>>({});
  const editor = useMemo(() => (drafts[chat] ??= withReact(createEditor())), [chat]);
  const [value, setValue] = useState('');
  document.title = `Discord | @${chat}`;
  const [selected, setSelected] = useState('');
  // Like Discord on a busy computer: a layer over everything, and a page that takes long to answer.
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!busy) return;
    const work = setInterval(() => { for (const end = performance.now() + 300; performance.now() < end;); }, 320);
    return () => clearInterval(work);
  }, [busy]);
  useEffect(() => {
    const look = () => setSelected(getSelection()!.toString());
    document.addEventListener('selectionchange', look);
    return () => document.removeEventListener('selectionchange', look);
  }, []);
  // What the page would send: the editor's own state, not what is on screen.
  const state = editor.children.map((n) => Node.string(n)).join('\n');

  return (
    <>
      <nav>
        {Object.keys(chats).map((name) => (
          <button key={name} id={`chat-${name}`} onClick={() => setChat(name)}>{name}</button>
        ))}
        <button id="busy" onClick={() => setBusy(true)}>Busy</button>
      </nav>
      <ol role="list" aria-label="Messages">
        {chats[chat].map((m, i) => (
          <li key={chat + i} id={`chat-messages-1-${i}`}>
            <div role="article">
              {m.reply && <div role="button"><div id="message-content-99" className="content">{m.reply}</div></div>}
              {m.author && (
                <h3>
                  <span role="button">{m.author}</span>{' '}
                  <span id={`message-timestamp-${i}`} role="time">10:0{i}</span>
                </h3>
              )}
              <div id={`message-content-${i}`} className="content">{m.text}</div>
              {m.picture && <div id={`message-accessories-${i}`} role="group"><img alt="Image" width="80" height="40" src="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'/>" /></div>}
              <div role="group" aria-label="Message actions"><button>Add reaction</button></div>
            </div>
          </li>
        ))}
      </ol>
      {chat === 'Web' && web}
      <Slate
        key={chat}
        editor={editor}
        initialValue={(editor.children.length ? editor.children : empty) as Descendant[]}
        onChange={() => setValue(editor.children.map((n) => Node.string(n)).join('\n'))}
      >
        <Editable
          role="textbox"
          aria-label={`Message @${chat}`}
          aria-multiline="true"
          autoFocus
          onKeyDown={(e) => {
            if (e.key !== 'Enter') return;
            e.preventDefault();
            if (e.shiftKey) return editor.insertBreak();
            setSent([...sent, state]);
          }}
        />
      </Slate>
      <textarea aria-label="Note" defaultValue="hello there" />
      <div role="combobox" aria-label="Search" aria-multiline="true" aria-expanded="false" contentEditable suppressContentEditableWarning>x</div>
      <output aria-label="Editor state" data-value={value}>{JSON.stringify(state)}</output>
      <output aria-label="Sent count">{`sent ${sent.length}`}</output>
      <output aria-label="Selection">{`selected ${selected}`}</output>
      {busy && (
        <div id="layer" role="group" aria-label="Layer" style={{ position: 'fixed', inset: 0, pointerEvents: 'none' }}>
          {/* Browsers only guess that something is on top if there is more in it. */}
          <div role="group" aria-label="In the layer" style={{ height: '100%' }} />
        </div>
      )}
    </>
  );
}

createRoot(document.getElementById('root')!).render(<App />);
