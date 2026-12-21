# Signing in to mail and calendar

RAIN signs in to Google and Microsoft straight from the phone, with OAuth and
PKCE. There is no server and no client secret: tokens stay in the phone's
secure store (Android Keystore, iPhone Keychain). Until a client ID is filled
in, the Connections page shows the service as "Not set up in this build yet".

Both IDs go in `crates/rain-core/apps.json`. They are public values, safe to
commit. The Android build reads the Google ID from the same file to claim the
sign-in return address, so nothing else needs editing.

```json
{
  "google_client_id": "1234567890-abc123.apps.googleusercontent.com",
  "microsoft_client_id": "00000000-0000-0000-0000-000000000000"
}
```

## Google (Gmail and Google Calendar)

Set up on 21 Dec 2026: Google Cloud project **RAIN** (`rain-518417`), External,
Testing, iOS client "RAIN phone app" for `in.saneai.rain`, home page
https://saneai.in/rain/, privacy https://saneai.in/privacy/, authorised domain
`saneai.in`. Gmail, Calendar, People, Tasks and Drive APIs are on. Add each
Gmail that tries RAIN under **Audience > Test users**.

In Google Cloud Console, in one project:

1. **APIs & Services > Library:** enable the **Gmail API** and the **Google
   Calendar API**.
2. **OAuth consent screen (Google Auth Platform):** user type External, app
   name RAIN, support mail hello@saneai.in, publishing status **Testing**.
   Add these scopes:
   - `openid`, `email`
   - `https://www.googleapis.com/auth/gmail.readonly`
   - `https://www.googleapis.com/auth/calendar.readonly`
   Add every Gmail address that will try RAIN as a **test user** (up to 100).
3. **Clients > Create client:** application type **iOS**, bundle ID
   `in.saneai.rain`. One iOS client serves both phones: Google no longer lets
   new Android clients return to the app by a custom scheme, and the iOS type
   does. Copy the client ID (ends in `.apps.googleusercontent.com`) into
   `google_client_id`.

RAIN returns to `com.googleusercontent.apps.<the part before .apps…>:/oauth2redirect`.
Google makes that address from the client ID; nothing to type.

Limits while the app is in Testing:
- Only listed test users can sign in, and they see an "unverified app" screen.
- Google ends the sign-in after **7 days**; the person signs in again from
  Connections.

For everyone: `gmail.readonly` is a **restricted** scope. Publishing needs
Google's verification and a yearly third-party security assessment (CASA).
The calendar scope only needs ordinary verification.

## Microsoft (Outlook mail and calendar)

In the Microsoft Entra admin center (entra.microsoft.com), **App
registrations > New registration**:

1. Name RAIN. Supported account types: **Accounts in any organizational
   directory and personal Microsoft accounts**.
2. Redirect URI: platform **Public client/native (mobile & desktop)**, value
   `in.saneai.rain://auth`.
3. **Authentication:** leave "Allow public client flows" on. No client
   secret or certificate.
4. **API permissions > Microsoft Graph > Delegated:** `User.Read`,
   `Mail.Read`, `Calendars.Read`, `offline_access` (plus `openid`, `email`).
   None needs admin consent for personal accounts; a work account's admin may
   still have to approve the app.
5. Copy the **Application (client) ID** into `microsoft_client_id`.

## Android release key (so updates install over each other)

Without these, CI signs the APK with a fresh debug key, and a new APK may not
install over the old one. Make one keystore once and keep a copy safe; a lost
key means people must uninstall to update.

```sh
keytool -genkeypair -v -keystore rain.keystore -alias rain \
  -keyalg RSA -keysize 4096 -validity 10000
base64 -w0 rain.keystore   # the value for RAIN_KEYSTORE_BASE64
```

Repository **Settings > Secrets and variables > Actions**, four secrets:
`RAIN_KEYSTORE_BASE64`, `RAIN_KEYSTORE_PASSWORD`, `RAIN_KEY_ALIAS` (`rain`),
`RAIN_KEY_PASSWORD`.

## If RAIN goes on Google Play

- **Reading texts (`READ_SMS`):** Play allows it only for apps whose main job
  needs it, after a Permissions Declaration Form. A spending tracker built on
  bank texts may not qualify. The website APK has no such limit.
- **Exact alarms (`USE_EXACT_ALARM`):** Play allows it only for alarm-clock and
  calendar apps. For Play, drop it and keep `SCHEDULE_EXACT_ALARM`: RAIN then
  asks once ("Ring reminders on time") and falls back to near-exact alarms.
