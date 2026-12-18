// Mirrors the API's pruning: decision_log cleanup in api/src/main.rs (7 and 30 days) and
// stream_attempts::RETENTION_HOURS (24). Change both together.
export const RETENTION = {
	searches: 'Searches and what sites sent are kept 7 days, tests 30.',
	streams: 'The streaming log is kept 1 day.'
};
