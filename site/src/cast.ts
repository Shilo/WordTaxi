import { getLocale, type Locale } from './i18n';

/** The parts of the story, in the order of the page. */
export const SCENES = ['game', 'since', 'apps', 'who', 'warning'] as const;
export type Scene = (typeof SCENES)[number];
/** Who sees what you translate. It decides your reply in "who". */
export const TRANSLATORS = ['pc', 'chatgpt', 'key'] as const;
export type Translator = (typeof TRANSLATORS)[number];

export interface Person {
  language: Locale;
  name: string;
  /** What they write, a line for each of their messages. Only the stand-in has all of them. Chinese has no
   * spaces, so \u200b says where a line may break, and \u00a0 where not. */
  says: Partial<Record<Scene, string>>;
  /** Your reply in their language, the way someone there types it. */
  hears: Record<Exclude<Scene, 'who'>, string> & Record<`who-${Translator}`, string>;
}

/** Invented people. Each one writes the way people of that language type to friends. */
const people = {
  toño: {
    language: 'es',
    name: 'Toño',
    says: { game: 'jajaja no manches\nqué partidazo' },
    hears: {
      game: '¿revancha mañana?',
      since: 'ni sé, nomás le pico dos veces a Ctrl',
      apps: 'Discord y, si los agregas, chats del navegador y otras apps de Windows',
      'who-pc': 'nadie, corre en mi compu',
      'who-chatgpt': 'solo OpenAI, y solo lo que traduzco',
      'who-key': 'solo el servicio que elegí, y solo lo que traduzco',
      warning: 'todavía no está firmado. Dale a «Más información» y luego a «Ejecutar de todas formas»',
    },
  },
  nagi: {
    language: 'ja',
    name: 'なぎ',
    says: { since: 'え、\nいつから\n日本語\n話せるの' },
    hears: {
      game: '明日もう一戦やる？',
      since: '話せないよ、Ctrlキーを2回押すだけ',
      apps: 'Discord。ブラウザのチャットとかも設定で追加できるよ',
      'who-pc': '誰にも送られないよ、自分のPCで翻訳してる',
      'who-chatgpt': 'OpenAIだけ。それも翻訳する文だけだよ',
      'who-key': '自分で選んだサービスだけ。それも翻訳する文だけだよ',
      warning: 'まだ署名がないんだ。「詳細情報」→「実行」',
    },
  },
  çağla: {
    language: 'tr',
    name: 'Çağla',
    says: { apps: 'ya ben de istiyorum\nnerelerde çalışıyo bu?' },
    hears: {
      game: 'yarın rövanş?',
      since: 'konuşamıyorum ya, Ctrl’ye iki kere basıyorum',
      apps: 'Discord’da. Tarayıcı sohbetleri ve başka Windows uygulamaları da eklenebiliyor',
      'who-pc': 'kimse, benim bilgisayarda çalışıyor',
      'who-chatgpt': 'sadece OpenAI, o da sadece çevirdiğimi',
      'who-key': 'sadece seçtiğim servis, o da sadece çevirdiğimi',
      warning: 'daha imzalanmadı. “Ek bilgi” → “Yine de çalıştır”',
    },
  },
  haram: {
    language: 'ko',
    name: '하람',
    says: { who: '잠깐만\n그럼 우리 얘기\n누가 봐??' },
    hears: {
      game: '내일 한 판 더?',
      since: '나 못해 ㅋㅋ Ctrl 두 번 누르는 거야',
      apps: '디스코드. 브라우저 채팅이나 다른 윈도우 앱도 추가할 수 있어',
      'who-pc': '아무도 안 봐, 내 컴퓨터에서 번역해',
      'who-chatgpt': 'OpenAI만 봐, 그것도 번역하는 글만',
      'who-key': '내가 고른 서비스만 봐, 그것도 번역하는 글만',
      warning: '아직 서명이 안 됐어. ‘추가 정보’ → ‘실행’',
    },
  },
  jörn: {
    language: 'de',
    name: 'Jörn',
    says: { warning: "so, hab's runtergeladen\nwieso meckert windows jetzt?" },
    hears: {
      game: 'morgen Revanche?',
      since: 'kann ich gar nicht, drück nur zweimal Strg',
      apps: 'Discord. Browserchats und andere Windows-Apps kannst du hinzufügen',
      'who-pc': 'niemand, läuft auf meinem Rechner',
      'who-chatgpt': 'nur OpenAI, und nur das, was ich übersetze',
      'who-key': 'nur der Dienst, den ich ausgesucht hab, und nur das, was ich übersetze',
      warning: 'ist noch nicht signiert. Klick auf „Weitere Informationen“, dann auf „Trotzdem ausführen“',
    },
  },
  xiaoman: {
    language: 'zh-Hans',
    name: '小满',
    says: {
      game: '哈哈哈离谱\n这把也\u200b太爽了',
      since: '等下\n你什么时候会中文了？',
      apps: '我也想要！\n哪些软件\u200b能用？',
      who: '等等\n那咱们聊天\u200b谁能看到啊？',
      warning: '我下好了\nWindows \u200b怎么弹\u200b警告了？',
    },
    hears: {
      game: '明天再打一把？',
      since: '不会啊，我就\u200b按了两下\u00a0Ctrl',
      apps: 'Discord 能用，网页聊天和别的 Windows 软件也能自己加',
      'who-pc': '没人看，在我电脑上翻的',
      'who-chatgpt': '只有 OpenAI，而且只看我翻译的那段',
      'who-key': '只有我选的服务，而且只看我翻译的那段',
      warning: '还没签名呢，先点“更多信息”，再点“仍要运行”',
    },
  },
} satisfies Record<string, Person>;

const main: Record<Scene, Person> = {
  game: people.toño,
  since: people.nagi,
  apps: people.çağla,
  who: people.haram,
  warning: people.jörn,
};

/** Who writes in this part of the page: never someone who writes in the visitor's language, because then
 * there would be nothing to translate. */
export const writer = (scene: Scene, reader: string = getLocale()): Person =>
  main[scene].language === reader ? people.xiaoman : main[scene];
