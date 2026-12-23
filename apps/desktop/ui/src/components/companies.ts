/** Bekannte Werbe- und Tracking-Adressen und wem sie gehören. Gilt inklusive aller Unteradressen. */
const COMPANIES: Record<string, string[]> = {
  Google: [
    "google.com", "google.de", "googleadservices.com", "googlesyndication.com", "googletagmanager.com",
    "googletagservices.com", "google-analytics.com", "doubleclick.net", "2mdn.net", "admob.com",
    "app-measurement.com", "crashlytics.com", "gstatic.com", "googleapis.com", "youtube.com",
  ],
  Meta: ["facebook.com", "facebook.net", "fbcdn.net", "instagram.com", "atdmt.com"],
  Amazon: ["amazon-adsystem.com", "amazon.com", "amazon.de", "assoc-amazon.com", "media-amazon.com"],
  Microsoft: [
    "microsoft.com", "clarity.ms", "bing.com", "msn.com", "live.com", "adnxs.com", "adnxs-simple.com",
    "msftncsi.com", "applicationinsights.azure.com", "visualstudio.com",
  ],
  LinkedIn: ["linkedin.com", "licdn.com"],
  Adobe: ["demdex.net", "omtrdc.net", "2o7.net", "everesttech.net", "adobedtm.com", "adobe.com"],
  Criteo: ["criteo.com", "criteo.net"],
  Taboola: ["taboola.com", "taboolasyndication.com"],
  Outbrain: ["outbrain.com", "outbrainimg.com", "zemanta.com"],
  TikTok: ["tiktok.com", "tiktokv.com", "tiktokcdn.com", "byteoversea.com"],
  X: ["twitter.com", "x.com", "ads-twitter.com", "t.co"],
  Yahoo: ["yahoo.com", "yahoodns.net", "advertising.com", "adtechus.com"],
  Yandex: ["yandex.ru", "yandex.net", "yandex.com", "mc.yandex.ru"],
  Pinterest: ["pinterest.com", "pinimg.com"],
  Snapchat: ["snapchat.com", "sc-static.net"],
  Reddit: ["reddit.com", "redditstatic.com", "redditmedia.com"],
  Hotjar: ["hotjar.com", "hotjar.io"],
  PubMatic: ["pubmatic.com"],
  Magnite: ["rubiconproject.com", "spotxchange.com", "spotx.tv"],
  "The Trade Desk": ["adsrvr.org"],
  "Index Exchange": ["casalemedia.com", "indexww.com"],
  OpenX: ["openx.net"],
  Comscore: ["scorecardresearch.com", "comscore.com"],
  INFOnline: ["ioam.de", "iocnt.net"],
  Unity: ["unityads.unity3d.com", "unity3d.com"],
  AppsFlyer: ["appsflyer.com", "appsflyersdk.com"],
  Adjust: ["adjust.com", "adjust.io"],
  Samsung: ["samsungads.com", "samsungacr.com"],
};

const OWNERS = new Map(Object.entries(COMPANIES).flatMap(([name, domains]) => domains.map((d) => [d, name])));

export function companyOf(host: string): string | null {
  for (let rest = host.toLowerCase(); rest.includes("."); rest = rest.slice(rest.indexOf(".") + 1)) {
    const owner = OWNERS.get(rest);
    if (owner) return owner;
  }
  return null;
}
