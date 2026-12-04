// English version of the legal pages (#584), shown when the interface is in English. The French version in Legal.tsx is
// the legally binding one; keep both in step when a text changes.
import type { ReactNode } from 'react'

type P = { F: (k: string) => ReactNode; contact: ReactNode; site?: string }

export const AVERTISSEMENT = 'This is a translation for your convenience. The French version is the legally binding one.'

export function MentionsEn({ F, site, contact }: P) {
  return <>
    <h1>Legal notice</h1>
    <p>The {site || 'POP'} website and the POP application are published and hosted under the following conditions, in accordance with French law no. 2004-575 of 21 June 2004 on confidence in the digital economy.</p>
    <h2>Publisher</h2>
    <ul>
      <li>{F('editor_name')}{' '}({F('editor_form')}{' '}with a share capital of {F('capital')})</li>
      <li>Registered office: {F('address')}</li>
      <li>SIREN / RCS: {F('siren')}</li>
      <li>EU VAT number: {F('vat')}</li>
      <li>Contact: {contact}{' '}· {F('phone')}</li>
      <li>Publication director: {F('publisher')}</li>
    </ul>
    <h2>Hosting</h2>
    <ul><li>{F('host_name')}</li><li>{F('host_address')}</li><li>{F('host_phone')}</li></ul>
    <h2>Intellectual property</h2>
    <p>The POP name, logo, texts, interface and code belong to the publisher. Content created by users remains their property (see the terms of use).</p>
    <h2>Third-party trademarks</h2>
    <p>POP is an independent service. It is not published, endorsed or sponsored by Epic Games. Fortnite, Unreal Editor for Fortnite (UEFN) and Unreal Engine are trademarks of Epic Games, Inc. Market figures come from Epic Games’ public Fortnite data API.</p>
  </>
}

export function PrivacyEn({ F, contact }: P) {
  return <>
    <h1>Privacy policy</h1>
    <p>This page explains which personal data POP uses, why, for how long, and how to exercise your rights, in accordance with the General Data Protection Regulation (GDPR) and the French Data Protection Act.</p>
    <h2>Data controller</h2>
    <p>{F('editor_name')}, {F('address')}. Contact for any question about your data: {contact}.</p>
    <h2>The data we use</h2>
    <table className="legal-table"><thead><tr><th>Data</th><th>Why</th><th>Legal basis</th><th>Retention</th></tr></thead><tbody>
      <tr><td>Account: display name, username, email address, password (stored with irreversible hashing), date you accepted the terms; if you use “Continue with Google” or “Continue with Discord”: that account’s identifier, your email address and name sent by Google or Discord</td><td>Create and run your account</td><td>Performance of the contract</td><td>As long as the account exists; deleted when the account is deleted</td></tr>
      <tr><td>Your work: maps, tasks, pages, whiteboards, comments, files and actors synced from UEFN, revenue sharing, studio profile</td><td>Provide the service you use</td><td>Performance of the contract</td><td>As long as the account or the studio exists</td></tr>
      <tr><td>Sessions: IP address, browser type, sign-in dates</td><td>Keep you signed in, show your devices, protect the account</td><td>Legitimate interest (security)</td><td>30 days at most, 14 days without activity</td></tr>
      <tr><td>Security log: sensitive actions (sign-in, password, administration) with the IP address</td><td>Detect and prove fraudulent access</td><td>Legitimate interest (security)</td><td>12 months</td></tr>
      <tr><td>Beta access request: name, email, studio, experience, links, message</td><td>Review your request and create your access</td><td>Pre-contractual measures</td><td>Until the account is created; 12 months if the request is declined</td></tr>
      <tr><td>POP Forge news (only if you ticked the box): email address, language, date and version of the accepted text</td><td>Send you POP Forge news (once or twice a month)</td><td>Consent, which you can withdraw at any time with the unsubscribe link in every email or by writing to us</td><td>Until you withdraw; at most 3 years after your last consent. On withdrawal, the address is deleted from the list</td></tr>
      <tr><td>Integration keys and tokens you add (Discord, GitHub, YouTube, Apify, Lore) and connected AI tokens (stored as a fingerprint)</td><td>Connect POP to the tools you choose</td><td>Performance of the contract</td><td>Until you remove them or delete the account</td></tr>
      <tr><td>Notifications</td><td>Let you know about what concerns you</td><td>Performance of the contract</td><td>6 months after being read</td></tr>
      <tr><td>Database backups</td><td>Restore the service after an outage</td><td>Legitimate interest</td><td>14 days</td></tr>
    </tbody></table>
    <p>POP shows no advertising, sells no data and uses no audience measurement or advertising tracking tool.</p>
    <h2>Public data used by the analysis</h2>
    <p>The market analysis uses public Fortnite island statistics provided by Epic Games (players, playtime, retention, titles, creators) and public TikTok and YouTube videos collected with the keys you add. This information is published by its authors; POP does not link it to any POP account.</p>
    <h2>Private figures shared with POP’s AI</h2>
    <p>If a studio member who can edit a map ticks “Share these figures, without names, to improve POP’s AI”, the impressions and clicks of the first three days imported from the Creator Portal for that map are used to train POP’s analysis AI, which runs on our servers. The box is unticked by default. These figures are used without the name of the map, the studio or any account, and are never shown to other studios or passed to any third party. We keep who gave consent and when. Unticking the box removes these figures from the next training run (once a day).</p>
    <h2>Who receives your data</h2>
    <ul>
      <li>If you choose “Continue with Google” or “Continue with Discord”, that service knows you are signing in to POP; POP only receives your identifier there, email address and name, and nothing else from that account.</li>
      <li>Members of your studios see what you share in those studios.</li>
      <li>POP’s host ({F('host_name')}) and, if emails are enabled, the email delivery service, as processors.</li>
      <li>Services you connect yourself (Discord, GitHub, the AI of your choice…) receive what you send them from POP, under their own rules.</li>
    </ul>
    <p>Fonts and video thumbnails are served by POP: your browser does not contact Google, TikTok or YouTube when you use POP. An image you insert yourself by its address in a page or a board is loaded from its original site.</p>
    <h2>Minors</h2>
    <p>POP is open from age 13. Between 13 and 15, the consent of a parent or holder of parental authority is required to create an account. A parent can write to us at any time to have a child’s account deleted.</p>
    <h2>Your rights</h2>
    <p>You can access your data, correct it, have it erased, retrieve it in a readable format (Settings → Export my data), restrict or object to some processing, and give instructions about what happens to it after your death. You can delete your account yourself in Settings. For anything else, write to {contact}: we reply within one month.</p>
    <p>If you believe your rights are not respected, you can lodge a complaint with the CNIL (cnil.fr).</p>
    <h2>Security</h2>
    <p>Encrypted connection (HTTPS), passwords stored with irreversible hashing, session cookie inaccessible to scripts and restricted to POP, sessions closed after 14 days without activity, list of signed-in devices with remote sign-out, and a log of sensitive actions.</p>
  </>
}

export function TermsEn({ F, contact }: P) {
  return <>
    <h1>Terms of use</h1>
    <p>These terms apply to anyone who uses POP, the online service that helps Fortnite (UEFN) map creators organise, build, launch and track their maps. By creating an account, you accept them.</p>
    <h2>1. Access to the service</h2>
    <p>POP is in private beta: access is by invitation, with a username created by the POP team. Some features may change, be added or be removed during the beta. Paid features are governed by the <a href="/cgv">terms of sale</a>.</p>
    <h2>2. Age</h2>
    <p>You must be at least 13 to use POP. Between 13 and 15, a parent’s consent is required. The parent then accepts these terms on the child’s behalf.</p>
    <h2>3. Your account</h2>
    <p>Your credentials are personal. Keep your password secret, do not reuse it elsewhere, and let us know at {contact} if you think someone else has access to your account. You can remotely close sessions open on other devices in Settings.</p>
    <h2>4. What is forbidden</h2>
    <ul>
      <li>Accessing or trying to access another user’s or studio’s data without being invited.</li>
      <li>Disrupting the service, bypassing its limits or protections, or querying it automatically outside the intended access (API and connected AIs).</li>
      <li>Publishing content that is unlawful, hateful, harassing, or infringes the rights of others.</li>
      <li>Using POP to create artificial engagement, spam, or maps that break Epic Games’ rules.</li>
    </ul>
    <h2>5. Your content</h2>
    <p>The maps, tasks, pages, boards and files you create remain yours or your studio’s. You only authorise us to store and display them to run the service. In a studio, the owner and admins manage members’ access.</p>
    <h2>6. Connected AIs and third-party tools</h2>
    <p>When you connect an AI (Claude, Cursor, Codex…) or a tool (Discord, GitHub…), it acts with the rights you give it. You remain responsible for what it does; every action is recorded in POP and can be undone when possible. Your subscription to these services is not included in POP.</p>
    <h2>7. Market analysis and map ideas</h2>
    <p>Figures, scores and map ideas are calculated from public data and provided for information only. They guarantee no result in Fortnite. POP is not affiliated with Epic Games and does not know the Discover algorithm beyond what Epic publishes.</p>
    <h2>8. Availability and liability</h2>
    <p>We do our best to keep POP available and to back up your data every day, without being able to guarantee there will never be any interruption. Regularly export what matters to you. Our liability is limited to direct damage caused by our fault, unless the law provides otherwise.</p>
    <h2>9. Suspension and closure</h2>
    <p>You can delete your account at any time in Settings. In the event of a serious breach of these terms, we may suspend an account, after warning you except in an emergency.</p>
    <h2>10. Changes</h2>
    <p>If these terms change, we let you know in POP before they take effect. If you refuse the new terms, you can delete your account.</p>
    <h2>11. Governing law</h2>
    <p>These terms are governed by French law. In the event of a dispute, first write to us at {contact} to find an amicable solution. Publisher: {F('editor_name')}.</p>
  </>
}

export function SalesEn({ F, contact }: P) {
  return <>
    <h1>Terms of sale</h1>
    <p>During the beta, POP is free: no payment is requested. The terms below will apply once payments open; you will be notified before any payment.</p>
    <h2>1. Plans</h2>
    <ul>
      <li><b>Free</b>: €0, with no time limit and no card. All of POP Forge for one map, alone or as a team.</li>
      <li><b>Forge Pro</b>: €24.99 per month. Unlimited maps, plus Analysis (map ideas, market, rising now, video trends) and the Discover tab. In a studio, members benefit from the studio Market when its creator has Forge Pro.</li>
      <li>If Forge Pro ends, the account goes back to the free version: no data is deleted, only creating new maps beyond one is blocked.</li>
    </ul>
    <p>Prices are in euros, including all taxes for consumers.</p>
    <h2>2. Order and payment</h2>
    <p>The order is confirmed upon online payment. The subscription is paid in advance and renews every month on the same date, until cancelled.</p>
    <h2>3. Cancellation</h2>
    <p>You can cancel at any time from your account, in a few clicks. The subscription stays active until the end of the month already paid, then is not renewed.</p>
    <h2>4. Right of withdrawal (consumers)</h2>
    <p>If you are a consumer, you have 14 days from subscribing to withdraw, without giving a reason, by writing to us at {contact} or from your account.</p>
    <ul>
      <li><b>Subscription</b>: if you asked to use the subscription immediately, before the end of the 14 days, and you withdraw, you are refunded the amount paid minus the share for the days already used.</li>
      <li><b>Credits</b>: you can withdraw for unused credits. Credits already used are not refunded: by using them before the end of the period, you asked to benefit from them immediately and acknowledged losing your right of withdrawal for them.</li>
    </ul>
    <p>The refund is made to the payment method used, no later than 14 days after your request.</p>
    <h2>5. Refunds outside withdrawal</h2>
    <p>A started month of subscription is not refunded, unless the service was unavailable through our fault for a significant time: write to us and we will find a solution. Credits do not expire as long as the account exists.</p>
    <h2>6. Businesses</h2>
    <p>If you subscribe for your professional activity, the right of withdrawal does not apply, except in the cases provided for by law.</p>
    <h2>7. Mediation</h2>
    <p>In the event of an unresolved dispute with us, a consumer can use the consumer mediator free of charge: {F('mediator_name')}{' '}({F('mediator_url')}).</p>
    <h2>8. Seller</h2>
    <p>{F('editor_name')}, {F('address')}, SIREN {F('siren')}.</p>
  </>
}

export function CookiesEn({ contact }: { contact: ReactNode }) {
  return <>
    <h1>Cookie policy</h1>
    <p>POP only uses cookies and local storage that are essential to run the service or to keep settings you choose yourself. No advertising cookie, no audience measurement, no social network, no third-party service. That is why POP does not ask for your consent and shows no banner: these trackers are exempt by law (article 82 of the French Data Protection Act and CNIL guidelines).</p>
    <table className="legal-table"><thead><tr><th>Name</th><th>Type</th><th>What it is for</th><th>Duration</th></tr></thead><tbody>
      <tr><td><code>__Host-pop_session</code></td><td>Cookie</td><td>Keep you signed in. Inaccessible to scripts, sent only to POP and only over HTTPS.</td><td>30 days at most, 14 days without activity, deleted when you sign out</td></tr>
      <tr><td><code>pop-lang</code></td><td>Local storage</td><td>Remember the language you chose</td><td>Until you delete it</td></tr>
      <tr><td><code>pop.dark</code></td><td>Local storage</td><td>Remember the light or dark theme</td><td>Until you delete it</td></tr>
      <tr><td><code>pop.map</code></td><td>Local storage</td><td>Reopen the last map used</td><td>Until you delete it</td></tr>
      <tr><td><code>pop-idea-pop</code></td><td>Local storage</td><td>Avoid showing you the same map idea alert twice</td><td>Until you delete it</td></tr>
    </tbody></table>
    <p>You can delete these items in your browser settings; you will then be signed out and your display settings will be lost. If POP ever added a non-essential tracker, it would only be set after your consent, and this page would be updated.</p>
    <p>Questions: {contact}.</p>
  </>
}
