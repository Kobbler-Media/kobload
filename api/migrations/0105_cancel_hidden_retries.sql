-- Removing a download used to only hide it, so one still waiting to be sent went out anyway.
UPDATE downloads SET status = 'cancelled', updated_at = NOW()
WHERE hidden AND status IN ('submitting', 'pending_retry');
