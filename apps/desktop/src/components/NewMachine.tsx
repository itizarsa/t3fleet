import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import type { Provider, UiState } from "../types";
import { cleanName, hourly, NAME_RE, suggestName } from "../machine";
import { Icon } from "./Icons";
import { ProjectList, useLocalProjects } from "./ProjectPicker";
import { SubHeader } from "./SubHeader";

interface Props {
  state: UiState;
  onNameChange: (name: string) => void;
  onCreate: (name: string, size: string, provider: Provider, projects: string[]) => void;
  onBack: () => void;
}

export function NewMachine({ state, onNameChange, onCreate, onBack }: Props) {
  const taken = state.machines.map((m) => m.name);
  const [name, setName] = useState(() => suggestName(taken));
  // Boat's own default: room for builds and tests without the large price.
  const [size, setSize] = useState(() => (state.sizes.some((s) => s.id === "default") ? "default" : (state.sizes[0]?.id ?? "")));
  const [provider, setProvider] = useState<Provider>("boat");
  const instabox = state.instabox?.ready ? state.instabox : null;
  // instabox sells one size, Boat's "default".
  const sizes = provider === "instabox" && instabox ? [{ id: "default", spec: instabox.spec, hourly: instabox.hourly }] : state.sizes;
  const chosenSize = provider === "instabox" ? "default" : size;
  const input = useRef<HTMLInputElement>(null);
  const projects = useLocalProjects();
  const [picked, setPicked] = useState<string[]>([]);
  const toggle = (id: string) => setPicked((p) => (p.includes(id) ? p.filter((x) => x !== id) : [...p, id]));

  useEffect(() => {
    input.current?.select();
  }, []);
  useEffect(() => onNameChange(name), [name, onNameChange]);

  const problem = !name
    ? "Give it a name"
    : !NAME_RE.test(name)
      ? "Start with a letter or number"
      : taken.includes(name)
        ? "You already have a machine with this name"
        : null;

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!problem && chosenSize) onCreate(name, chosenSize, provider, picked);
  };

  return (
    <form className="view" onSubmit={submit}>
      <SubHeader title="New machine" onBack={onBack} />
      <div className="view-body">
        <div className="field">
          <label className="caption" htmlFor="machine-name">
            name
          </label>
          <span className="prompt-input">
            <span className="prompt-sign" aria-hidden>
              $
            </span>
            <input
              id="machine-name"
              ref={input}
              aria-describedby="machine-name-hint"
              value={name}
              onChange={(e) => setName(cleanName(e.target.value))}
              spellCheck={false}
              autoComplete="off"
              aria-invalid={!!problem}
            />
          </span>
          <span id="machine-name-hint" className={`hint${problem && name ? " is-error" : ""}`}>
            {problem ?? "Shows up under this name in T3 Code"}
          </span>
        </div>

        {instabox && (
          <fieldset className="field">
            <legend className="caption">host</legend>
            <div className="sizes" role="radiogroup">
              {(["boat", "instabox"] as const).map((p) => (
                <label key={p} className={`size${provider === p ? " is-on" : ""}`}>
                  <input type="radio" name="provider" value={p} checked={provider === p} onChange={() => setProvider(p)} />
                  <span className="size-name">{p === "boat" ? "Boat" : "instabox"}</span>
                  <span className="size-spec">{p === "boat" ? "boat.dev" : "instabox.sh"}</span>
                </label>
              ))}
            </div>
          </fieldset>
        )}

        <fieldset className="field">
          <legend className="caption">size</legend>
          <div className="sizes" role="radiogroup">
            {sizes.map((s) => (
              <label key={s.id} className={`size${chosenSize === s.id ? " is-on" : ""}`}>
                <input type="radio" name="size" value={s.id} checked={chosenSize === s.id} onChange={() => setSize(s.id)} />
                <span className="size-name">{s.id}</span>
                <span className="size-spec">{s.spec}</span>
                <span className="size-price">{hourly(s.hourly)}</span>
              </label>
            ))}
          </div>
          <span className="hint">
            Billed only while awake · sleeps 3 min after agents finish · {provider === "instabox" ? "one size on instabox" : "resize anytime"}
          </span>
        </fieldset>

        <fieldset className="field">
          <legend className="caption">projects</legend>
          <div className="pick pick-checklist" role="group" aria-label="Projects to add">
            <div className="pick-scroll">
              <ProjectList
                projects={projects}
                shown={projects.list ?? []}
                query=""
                option={(p) => {
                  const on = picked.includes(p.id);
                  // One clone per repository: another project of the same repo is already picked.
                  const sameRepo = !on && (projects.list ?? []).some((o) => o.repoKey === p.repoKey && picked.includes(o.id));
                  const flip = () => !sameRepo && toggle(p.id);
                  return {
                    role: "checkbox",
                    tabIndex: 0,
                    "aria-checked": on,
                    "aria-disabled": sameRepo,
                    className: `pick-option${on ? " is-active" : ""}${sameRepo ? " is-done" : ""}`,
                    onClick: flip,
                    onKeyDown: (e: KeyboardEvent) => {
                      if (e.key === " " || e.key === "Enter") {
                        e.preventDefault();
                        flip();
                      }
                    },
                    badge: on ? (
                      <span className="line-ok">
                        <Icon name="check" size={10} />
                      </span>
                    ) : null,
                  };
                }}
              />
            </div>
          </div>
          <span className="hint">Optional · cloned from git once it's up, .env files included</span>
        </fieldset>
      </div>
      <div className="view-foot">
        <button type="submit" className="btn btn-solid btn-lg" disabled={!!problem || !chosenSize}>
          Launch machine
        </button>
        <p className="foot-note">
          Takes about a minute{picked.length ? `, then ${picked.length} ${picked.length === 1 ? "project" : "projects"}` : ""}. T3 Code
          will ask to add it.
        </p>
      </div>
    </form>
  );
}
