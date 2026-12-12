use super::{AggregationApiError as Error, GatewayClient};
use vw_api_app_aggregation::AggregationQuery;
use vw_api_app_aggregation::OmpDirectoryState;
use vw_api_app_aggregation::OmpDirectoryWrite;
use vw_api_app_aggregation::PiDirectoryState;
use vw_api_app_aggregation::PiDirectoryWrite;

impl GatewayClient {
    pub async fn pi_directory_state(
        &self,
        query: &AggregationQuery,
    ) -> Result<PiDirectoryState, Error> {
        gateway_aggregation_native::GatewayAggregationNativeClient::new(self.transport.clone())
            .pi_directory_state(query).await
    }
    pub async fn pi_directory_entry(
        &self,
        id: &str,
        body: &PiDirectoryWrite,
    ) -> Result<PiDirectoryState, Error> {
        gateway_aggregation_native::GatewayAggregationNativeClient::new(self.transport.clone())
            .pi_directory_entry(id, body)
            .await
    }
    pub async fn omp_directory_state(
        &self,
        query: &AggregationQuery,
    ) -> Result<OmpDirectoryState, Error> {
        gateway_aggregation_native::GatewayAggregationNativeClient::new(self.transport.clone())
            .omp_directory_state(query).await
    }
    pub async fn omp_directory_entry(
        &self,
        id: &str,
        body: &OmpDirectoryWrite,
    ) -> Result<OmpDirectoryState, Error> {
        gateway_aggregation_native::GatewayAggregationNativeClient::new(self.transport.clone())
            .omp_directory_entry(id, body)
            .await
    }
}
