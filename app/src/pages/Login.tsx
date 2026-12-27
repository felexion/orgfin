// SPDX-License-Identifier: GPL-3.0-or-later
// What stands between opening OrgFin and the books.

import { Alert, Anchor, Button, PasswordInput, Stack, Text } from "@mantine/core";
import { type ReactNode, useState } from "react";
import { api } from "../api";
import { Problem, TextField, useAction } from "../ui";

export function Login({ exists }: { exists: boolean }) {
  const [forgot, setForgot] = useState(false);
  if (!exists) return <NewLogin />;
  if (forgot) return <NewLogin onBack={() => setForgot(false)} />;
  return <SignIn onForgot={() => setForgot(true)} />;
}

function Gate({
  title,
  text,
  submit,
  onSubmit,
  children,
  footer,
}: {
  title: string;
  text: string;
  submit: string;
  onSubmit: () => Promise<unknown>;
  children: ReactNode;
  footer?: ReactNode;
}) {
  const { busy, error, run } = useAction();
  return (
    <div className="gate">
      <div>
        <span className="logotype" role="img" aria-label="OrgFin" />
        <h1>{title}</h1>
        <Text size="sm" c="dimmed" mb="lg">
          {text}
        </Text>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (!busy) run(onSubmit);
          }}
        >
          <Stack gap="sm">
            {children}
            <Problem text={error} />
            <Button type="submit" loading={busy} fullWidth mt="xs">
              {submit}
            </Button>
            {footer}
          </Stack>
        </form>
      </div>
    </div>
  );
}

function SignIn({ onForgot }: { onForgot: () => void }) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  return (
    <Gate
      title="Sign in"
      text="Enter your username and password to open the books."
      submit="Sign in"
      onSubmit={() => api.signIn(username, password)}
      footer={
        <Anchor component="button" type="button" size="sm" onClick={onForgot}>
          I forgot the password
        </Anchor>
      }
    >
      <TextField label="Username" required autoFocus value={username} onChange={setUsername} />
      <PasswordInput
        label="Password"
        required
        value={password}
        onChange={(e) => setPassword(e.currentTarget.value)}
      />
    </Gate>
  );
}

export const same = (password: string, again: string) => {
  if (password !== again) throw new Error("The two passwords are not the same.");
};

/** The new password, typed twice. */
export function NewPassword({
  password,
  again,
  onPassword,
  onAgain,
}: {
  password: string;
  again: string;
  onPassword: (v: string) => void;
  onAgain: (v: string) => void;
}) {
  return (
    <>
      <PasswordInput
        label="New password"
        description="At least 8 characters"
        required
        value={password}
        onChange={(e) => onPassword(e.currentTarget.value)}
      />
      <PasswordInput
        label="Type it again"
        required
        value={again}
        onChange={(e) => onAgain(e.currentTarget.value)}
      />
    </>
  );
}

/** The first sign-in, or a new one after a forgotten password. */
function NewLogin({ onBack }: { onBack?: () => void }) {
  const [passphrase, setPassphrase] = useState("");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  return (
    <Gate
      title={onBack ? "Set a new password" : "Create your sign-in"}
      text={
        onBack
          ? "The backup passphrase on the printed recovery sheet proves the books are yours."
          : "OrgFin asks for this username and password every time it opens."
      }
      submit={onBack ? "Set it and sign in" : "Create it"}
      onSubmit={async () => {
        same(password, again);
        if (onBack) await api.resetLogin(passphrase, username, password);
        else await api.createLogin(username, password);
      }}
      footer={
        onBack && (
          <Anchor component="button" type="button" size="sm" onClick={onBack}>
            Back to sign in
          </Anchor>
        )
      }
    >
      {onBack && (
        <TextField
          label="Backup passphrase"
          required
          autoFocus
          value={passphrase}
          onChange={setPassphrase}
          styles={{ input: { fontFamily: "var(--mono)" } }}
        />
      )}
      <TextField
        label="Username"
        required
        autoFocus={!onBack}
        value={username}
        onChange={setUsername}
      />
      <NewPassword password={password} again={again} onPassword={setPassword} onAgain={setAgain} />
      {!onBack && (
        <Alert>
          <Text size="sm">
            This locks the screen. The books file itself is not encrypted yet, so keep a password on
            your computer account too.
          </Text>
        </Alert>
      )}
    </Gate>
  );
}
