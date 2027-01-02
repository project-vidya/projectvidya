-- A one-time link opens a fee receipt or a certificate too, not only a report card. Each link names
-- exactly one of the three; `documents::new_link` never makes one with two.
ALTER TABLE pdf_links
  MODIFY report_card_id BIGINT UNSIGNED NULL,
  ADD COLUMN receipt_id BIGINT UNSIGNED NULL AFTER report_card_id,
  ADD COLUMN certificate_id BIGINT UNSIGNED NULL AFTER receipt_id,
  ADD FOREIGN KEY (school_id, receipt_id) REFERENCES receipts (school_id, id),
  ADD FOREIGN KEY (school_id, certificate_id) REFERENCES certificate_requests (school_id, id);
