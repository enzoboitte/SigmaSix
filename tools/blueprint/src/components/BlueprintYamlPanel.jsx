/**
 * Panneau « YAML » du blueprint — édition texte du graphe de mini-jeux.
 *
 * Rôle :
 * - afficher le blueprint sous forme de YAML éditable (zone texte) ;
 * - synchroniser le YAML avec l'objet blueprint :
 *   - quand `blueprint` change (édité ailleurs), le YAML est régénéré ;
 *   - quand l'utilisateur édite le YAML, `onBlueprintChange` est appelé avec
 *     l'objet normalisé (lecture/édition bidirectionnelle) ;
 * - charger un fichier `.yml` / `.yaml` (input file) ;
 * - télécharger le YAML courant en fichier `.yml` ;
 * - afficher les erreurs de parsing et de validation (`parse` +
 *   `validateBlueprint`) et les notifier via `onErrorsChange`.
 *
 * Le panneau est contrôlé : il reçoit `blueprint` et notifie les changements
 * via `onBlueprintChange`. Les erreurs sont calculées en interne (parse puis
 * `validateBlueprint`) et notifiées via `onErrorsChange` pour affichage
 * externe.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { parse, dump } from '../yaml.js';
import { normalizeBlueprint, validateBlueprint } from '../blueprintSchema.js';

/**
 * Nettoie un nom de fichier pour le téléchargement.
 * @param {string} name nom du blueprint
 * @returns {string} nom de fichier `.yml` utilisable
 */
function toFilename(name) {
  const base =
    typeof name === 'string' && name.trim() !== ''
      ? name.trim().replace(/[\\/:*?"<>|]+/g, '-').replace(/\s+/g, '_')
      : 'blueprint';
  return `${base}.yml`;
}

/**
 * Panneau YAML synchronisé avec l'objet blueprint.
 *
 * @param {object} props
 * @param {object} props.blueprint objet blueprint courant (format du schéma)
 * @param {(blueprint: object) => void} [props.onBlueprintChange] appelé quand le YAML édité est parsé avec succès
 * @param {(errors: string[]) => void} [props.onErrorsChange] appelé à chaque recalcul des erreurs
 * @param {boolean} [props.disabled] désactive l'édition et les actions fichier
 */
export default function BlueprintYamlPanel({
  blueprint,
  onBlueprintChange,
  onErrorsChange,
  disabled = false,
}) {
  // Texte YAML affiché dans la zone d'édition.
  const [text, setText] = useState(() => dump(blueprint));

  // Erreurs courantes : parsing (`parseError`) + validation (`validationErrors`).
  const [parseError, setParseError] = useState(null);
  const [validationErrors, setValidationErrors] = useState([]);

  // Nom du fichier chargé (pour le titre / le téléchargement).
  const [fileName, setFileName] = useState(null);

  // Message de confirmation (chargement, téléchargement).
  const [status, setStatus] = useState(null);

  // Ref pour l'input file caché.
  const fileInputRef = useRef(null);

  // Drapeau : la prochaine régénération depuis `blueprint` vient de notre
  // propre édition (évite une boucle texte -> objet -> texte).
  const selfEditRef = useRef(false);

  /* ---------------------------------------------------------------- */
  /* Synchronisation blueprint -> texte                                */
  /* ---------------------------------------------------------------- */

  useEffect(() => {
    if (selfEditRef.current) {
      selfEditRef.current = false;
      return;
    }
    setText(dump(blueprint));
    setParseError(null);
  }, [blueprint]);

  /* ---------------------------------------------------------------- */
  /* Analyse du texte : parse + validation                             */
  /* ---------------------------------------------------------------- */

  const analyze = useCallback(
    (src) => {
      let obj;
      try {
        obj = parse(src);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        setParseError(message);
        setValidationErrors([]);
        if (typeof onErrorsChange === 'function') onErrorsChange([message]);
        return null;
      }
      setParseError(null);
      const errors = validateBlueprint(obj);
      setValidationErrors(errors);
      if (typeof onErrorsChange === 'function') onErrorsChange(errors);
      return errors.length ? null : obj;
    },
    [onErrorsChange],
  );

  // Recalcule les erreurs quand le texte change (sans notifier l'objet).
  useEffect(() => {
    analyze(text);
  }, [text, analyze]);

  /* ---------------------------------------------------------------- */
  /* Édition manuelle                                                  */
  /* ---------------------------------------------------------------- */

  const handleTextChange = (event) => {
    const next = event.target.value;
    setText(next);
    setStatus(null);
    const obj = analyze(next);
    if (obj !== null && typeof onBlueprintChange === 'function') {
      selfEditRef.current = true;
      onBlueprintChange(normalizeBlueprint(obj));
    }
  };

  /* ---------------------------------------------------------------- */
  /* Chargement d'un fichier .yml                                      */
  /* ---------------------------------------------------------------- */

  const handleFileSelected = (event) => {
    const file = event.target.files && event.target.files[0];
    if (!file) return;

    const reader = new FileReader();
    reader.onload = () => {
      const src = typeof reader.result === 'string' ? reader.result : '';
      setText(src);
      setFileName(file.name);
      setStatus(null);
      const obj = analyze(src);
      if (obj !== null && typeof onBlueprintChange === 'function') {
        selfEditRef.current = true;
        onBlueprintChange(normalizeBlueprint(obj));
      }
    };
    reader.onerror = () => {
      setParseError(`Impossible de lire le fichier « ${file.name} ».`);
    };
    reader.readAsText(file);

    // Permet de recharger le même fichier sans blocage.
    event.target.value = '';
  };

  const handleLoadClick = () => {
    if (fileInputRef.current) fileInputRef.current.click();
  };

  /* ---------------------------------------------------------------- */
  /* Téléchargement du .yml                                            */
  /* ---------------------------------------------------------------- */

  const handleDownload = () => {
    const name = toFilename(
      fileName ? fileName.replace(/\.ya?ml$/i, '') : blueprint && blueprint.name,
    );
    const blob = new Blob([text], { type: 'text/yaml;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = name;
    document.body.appendChild(anchor);
    anchor.click();
    document.body.removeChild(anchor);
    URL.revokeObjectURL(url);
    setStatus(`Fichier « ${name} » téléchargé.`);
  };

  /* ---------------------------------------------------------------- */
  /* Rendu                                                             */
  /* ---------------------------------------------------------------- */

  const errors = useMemo(() => {
    const all = [];
    if (parseError) all.push(`Erreur de syntaxe YAML — ${parseError}`);
    all.push(...validationErrors);
    return all;
  }, [parseError, validationErrors]);

  return (
    <section className="card yaml-panel" aria-label="Édition YAML du blueprint">
      <div className="card-header">
        <h2>Fichier YAML</h2>
        <span className={`badge ${errors.length === 0 ? 'badge-ok' : 'badge-error'}`}>
          {errors.length === 0 ? 'Valide' : `${errors.length} erreur${errors.length > 1 ? 's' : ''}`}
        </span>
      </div>

      <div className="card-body">
        <div className="yaml-editor">
          <label className="field-label" htmlFor="blueprint-yaml-text">
            Contenu YAML {fileName ? `— ${fileName}` : ''}
          </label>
          <textarea
            id="blueprint-yaml-text"
            className="textarea"
            value={text}
            onChange={handleTextChange}
            disabled={disabled}
            spellCheck={false}
            aria-invalid={errors.length > 0}
            aria-describedby="blueprint-yaml-errors"
          />
        </div>

        {/* Erreurs de parsing / validation */}
        <div id="blueprint-yaml-errors" role="status" aria-live="polite">
          {errors.length === 0 ? (
            <p className="message message-ok">
              YAML valide : le blueprint respecte le schéma.
            </p>
          ) : (
            <ul className="message message-error" aria-label="Erreurs de validation">
              {errors.map((err, i) => (
                <li key={i}>{err}</li>
              ))}
            </ul>
          )}
        </div>

        {status && <p className="field-hint">{status}</p>}
      </div>

      <div className="card-footer">
        {/* Input file caché : déclenché par le bouton « Charger » */}
        <input
          ref={fileInputRef}
          type="file"
          accept=".yml,.yaml,text/yaml"
          className="sr-only"
          onChange={handleFileSelected}
          disabled={disabled}
          aria-hidden="true"
          tabIndex={-1}
        />
        <button
          type="button"
          className="btn btn-sm"
          onClick={handleLoadClick}
          disabled={disabled}
          title="Charger un fichier .yml"
        >
          Charger un fichier .yml
        </button>
        <button
          type="button"
          className="btn btn-sm btn-primary"
          onClick={handleDownload}
          disabled={disabled || errors.length > 0}
          title="Télécharger le fichier .yml"
        >
          Télécharger le .yml
        </button>
      </div>
    </section>
  );
}