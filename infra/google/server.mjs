// Stands in for Google's sign-in during development and tests, as the mailbox does for email.
// Anyone can say they are anyone here, so it must never be reachable from outside.
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';

const CLIENT = 'development-only-client';
const SECRET = 'development-only-client-secret';

const escape = (text) => String(text ?? '').replace(/[&<>"]/g, (sign) => `&#${sign.charCodeAt(0)};`);
const pack = (value) => Buffer.from(JSON.stringify(value)).toString('base64url');

const page = (query) => `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Not really Google</title>
<style>body{font:16px system-ui;max-width:320px;margin:48px auto;padding:0 16px}label{display:grid;gap:4px;margin:16px 0}
input:not([type=checkbox]),button{font:inherit;padding:12px;width:100%;box-sizing:border-box}</style>
<h1>Not really Google</h1><p>For development only. Say who you are.</p>
<form action="/choose">
${['redirect_uri', 'state', 'code_challenge'].map((name) => `<input type="hidden" name="${name}" value="${escape(query.get(name))}">`).join('\n')}
<label>Email <input name="email" type="email" required></label>
<label>Name <input name="name" required></label>
<p><input id="unsure" name="unsure" type="checkbox"> <label for="unsure" style="display:inline">Google can't vouch for this address</label></p>
<button>Continue</button></form></html>`;

function answer(response, status, type, body, headers = {}) {
  response.writeHead(status, { 'content-type': type, ...headers }).end(body);
}

createServer(async (request, response) => {
  const url = new URL(request.url, 'http://localhost');
  const query = url.searchParams;
  if (url.pathname === '/auth') return answer(response, 200, 'text/html', page(query));
  if (url.pathname === '/choose') {
    const email = query.get('email');
    // Everything is in the code itself, so tests can make one without this page.
    const code = pack({
      sub: `google-${email}`, email, name: query.get('name'), email_verified: true,
      ...(query.has('unsure') ? {} : { hd: email.split('@')[1] }), challenge: query.get('code_challenge'),
    });
    const back = new URL(query.get('redirect_uri'));
    back.searchParams.set('state', query.get('state'));
    back.searchParams.set('code', code);
    return answer(response, 303, 'text/plain', '', { location: back.href });
  }
  if (url.pathname === '/token' && request.method === 'POST') {
    let body = '';
    for await (const part of request) body += part;
    const form = new URLSearchParams(body);
    try {
      const { challenge, ...claims } = JSON.parse(Buffer.from(form.get('code'), 'base64url'));
      const proven = createHash('sha256').update(form.get('code_verifier')).digest('base64url') === challenge;
      const ours = form.get('client_id') === CLIENT && form.get('client_secret') === SECRET && form.get('grant_type') === 'authorization_code';
      if (proven && ours) {
        const token = { iss: 'https://accounts.google.com', aud: CLIENT, exp: Math.floor(Date.now() / 1000) + 3600, ...claims };
        return answer(response, 200, 'application/json', JSON.stringify({ id_token: `${pack({ alg: 'RS256' })}.${pack(token)}.not-signed` }));
      }
    } catch {
      // Not a code of ours.
    }
    return answer(response, 400, 'application/json', JSON.stringify({ error: 'invalid_grant' }));
  }
  answer(response, 404, 'text/plain', '');
}).listen(8080);
