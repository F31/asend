use std::fmt;

pub const CREDIT_WINDOW: u64 = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditError {
    FlowError,
}

impl fmt::Display for CreditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FlowError => f.write_str("FLOW_ERROR"),
        }
    }
}

impl std::error::Error for CreditError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditUpdate {
    Equal,
    Advanced,
    Regressed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditWindow {
    limit: u64,
    used: u64,
    anomalies: u64,
}

impl CreditWindow {
    pub fn new(limit: u64) -> Self {
        Self {
            limit,
            used: 0,
            anomalies: 0,
        }
    }

    pub fn limit(&self) -> u64 {
        self.limit
    }

    pub fn used(&self) -> u64 {
        self.used
    }

    pub fn available(&self) -> u64 {
        self.limit - self.used
    }

    pub fn anomalies(&self) -> u64 {
        self.anomalies
    }

    pub fn grant(&mut self, new_limit: u64) -> Result<CreditUpdate, CreditError> {
        if new_limit == self.limit {
            return Ok(CreditUpdate::Equal);
        }
        if new_limit < self.limit {
            self.anomalies += 1;
            return Ok(CreditUpdate::Regressed);
        }
        let bound = self
            .used
            .checked_add(CREDIT_WINDOW)
            .ok_or(CreditError::FlowError)?;
        if new_limit > bound {
            return Err(CreditError::FlowError);
        }
        self.limit = new_limit;
        Ok(CreditUpdate::Advanced)
    }

    pub fn consume(&mut self, bytes: u64) -> Result<u64, CreditError> {
        let end = self.used.checked_add(bytes).ok_or(CreditError::FlowError)?;
        if end > self.limit {
            return Err(CreditError::FlowError);
        }
        self.used = end;
        Ok(self.available())
    }
}
