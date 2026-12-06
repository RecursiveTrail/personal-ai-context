type Props = {
  current: string;
  latest: string;
  onView: () => void;
  onDismiss: () => void;
};

export function UpdateBanner({ current, latest, onView, onDismiss }: Props) {
  return (
    <div className="updateBanner" role="status" aria-label="Update available">
      <p className="updateBannerText">
        Update available: {latest} (you have {current}).
      </p>
      <div className="updateBannerActions">
        <button type="button" className="primary" onClick={onView}>
          View
        </button>
        <button type="button" onClick={onDismiss}>
          Dismiss
        </button>
      </div>
    </div>
  );
}
