# Debrid sign-in with a code

**Status:** Draft · **Area:** providers / UI

## Problem

Connecting Real-Debrid or AllDebrid means finding a long token on a website and
pasting it. That is slow on a phone and nearly impossible with a TV remote. A
short code that the user enters on any device would fix both.

## Current state

- Kinema stores one pasted token per service in the OS keyring and verifies it
  before saving ([credentials](../architecture/providers.md#credentials)).
- Both services document a code flow. This was read from their public API pages
  on 2026-12-28 and has **not been tried**.

| | [AllDebrid PIN](https://docs.alldebrid.com/#pin-auth) | [Real-Debrid device flow](https://api.real-debrid.com/#device_auth_no_secret) |
| --- | --- | --- |
| Start | `GET /v4.1/pin/get` | `/oauth/v2/device/code` with `new_credentials=yes` |
| Code valid for | 10 minutes | 30 minutes in the documented example |
| Link with the code filled in | Yes (`user_url`) | Not documented |
| Result | An API key, like the pasted one | A client ID and secret for this user, an access token that expires, and a refresh token |
| Storage change | None expected | **Yes:** several secrets and renewal |
| App registration | None documented | A public client ID for open-source apps, which "can have stricter limits" |

## Options

1. **AllDebrid only.** Low risk, because the result is stored as today. The two
   services would then connect differently.
2. **AllDebrid first, then Real-Debrid.** Proves the UI on the simple flow, then
   takes the credential change on its own.
3. **Both together.** Consistent at once, but ties a simple feature to a
   high-risk one.

## Recommendation

Option 2. Pasting a token stays available for both.

**UI.** The connect panel shows the code in large type, the address, **Open
page** and the time left. At TV density it also shows a QR code. States: waiting,
expired (**Get a new code**), unreachable and connected. Closing the panel stops
polling.

**Rules**

- Polling runs on the application worker with an owner, a generation and the
  service's interval and expiry. It never outlives the panel.
- The PIN, device code and every returned secret stay out of logs.
- The new credential is verified before it replaces the old one.

**Real-Debrid also needs**

- A new keyring entry that holds the set of secrets together, so a partial write
  can't leave half a sign-in. Existing pasted tokens keep their entry and keep
  working.
- One renewal at a time, bounded, on a worker. A renewal that can't reach the
  service is "couldn't reach", not "signed out". Only a refusal asks the user to
  sign in again.
- A check that a renewal during playback doesn't end the session. Today a
  credential change does.

## Open questions

- Does the public Real-Debrid client ID allow every call Kinema makes? Its
  documented scopes are unrestrict, torrents, downloads and user.
- How strict are its limits in practice, or should Kinema register its own app?
- Does Real-Debrid replace the refresh token on every renewal?
